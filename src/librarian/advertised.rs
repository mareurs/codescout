//! The `doc` schema as `list_tools` advertises it: the full callable schema minus the actions
//! that stay callable but are not listed, and minus the parameters only those actions read
//! (`DOC_HIDDEN`), and edits the descriptions of kept properties so that none names a removed
//! parameter (`DOC_TEXT_EDITS`). The callable schema keeps all of it.

use serde_json::Value;
use std::collections::BTreeSet;

/// The `doc` actions that stay callable but are not advertised, each with the parameters only
/// that action reads. A parameter that a visible action also reads is absent. `augment` is read by
/// `create` too, but `create` only refuses it, so it leaves with the action: the call still parses
/// and answers the one-line refusal.
pub(crate) const DOC_HIDDEN: &[(&str, &[&str])] = &[
    ("state_at", &["commit", "timestamp"]),
    ("rekey_prefix", &["from", "to"]),
    ("link", &["src_id", "dst_id", "rel"]),
    ("graph", &["depth", "rels", "include_events"]),
    ("event_list", &["kinds", "since", "until"]),
    ("augment", &["merge", "augment"]),
];

/// Text edits to the descriptions of kept properties, applied to the advertised schema only: each
/// is (path, text to find, replacement), the path being `prop` or `prop.sub`. They remove the
/// clauses that describe a hidden action and the references to a hidden parameter, which the
/// advertised schema no longer has. The callable schema keeps its text, which the door and
/// `codescout py` read. A text that is not found leaves the description as it was; a test fails
/// then, so an edit cannot go stale unseen.
pub(crate) const DOC_TEXT_EDITS: &[(&str, &str, &str)] = &[
    (
        "limit",
        " event_list: max events (default 50).",
        "",
    ),
    (
        "force",
        "delete and rekey_prefix are DRY RUNS by default and return what WOULD change: delete removes the file",
        "delete is a DRY RUN by default and returns what WOULD change: it removes the file",
    ),
    (
        "force",
        " and rekey_prefix rewrites the ledger's markdown and the sidecar it declares.",
        ".",
    ),
];

/// The schema `list_tools` advertises for `tool_name`: `schema` itself, except for `doc`, which
/// loses the actions of [`DOC_HIDDEN`] and the parameters only they read, and has the text
/// edits of [`DOC_TEXT_EDITS`] applied to the descriptions that stay.
pub(crate) fn advertised_schema(tool_name: &str, schema: Value) -> Value {
    if tool_name == "doc" {
        let schema = without_actions(schema, DOC_HIDDEN);
        apply_text_edits(schema, DOC_TEXT_EDITS)
    } else {
        schema
    }
}

/// Apply each (path, find, replace) edit to the `description` at that path. A path that is
/// absent, a description that is not a string, or a text that is not found changes nothing.
fn apply_text_edits(mut schema: Value, edits: &[(&str, &str, &str)]) -> Value {
    for (path, from, to) in edits {
        let pointer = format!(
            "/properties/{}/description",
            path.replace('.', "/properties/")
        );
        if let Some(Value::String(text)) = schema.pointer_mut(&pointer) {
            *text = text.replace(from, to);
        }
    }
    schema
}

/// Remove each hidden action from `properties.action.enum`, remove the listed properties (and
/// their names from `required`), and strip the hidden actions from the label of each remaining
/// property. The label is the text before the first `:` of its `description`, split on `/`; the
/// text after the `:` is left as it was.
///
/// A label that stripping would empty is left whole.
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
    fn the_eight_actions_leave_the_enum() {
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
    fn the_removed_properties_are_exactly_the_fifteen() {
        let removed: BTreeSet<String> = names(&callable())
            .difference(&names(&advertised()))
            .cloned()
            .collect();
        let expected: BTreeSet<String> = [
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
            "kinds",
            "since",
            "until",
            "merge",
            "augment",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(expected.len(), 15);
        assert_eq!(removed, expected);
    }

    #[test]
    fn a_parameter_a_visible_action_reads_survives() {
        let adv = advertised();
        let adv_names = names(&adv);
        for p in [
            "id", "event", "scope", "limit", "force", "entry", "patch", "filter",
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
        for p in names(&adv) {
            for t in label(&adv, &p) {
                assert!(
                    !all_actions.contains(&t) || visible.contains(&t),
                    "`{p}` label names hidden action `{t}`"
                );
            }
        }
        // `scope` read `find:` and `force` read `update/delete/rekey_prefix:`.
        assert_eq!(label(&adv, "scope"), ["find"]);
        assert_eq!(label(&adv, "force"), ["update", "delete"]);
        // The text after the label is untouched where no text edit applies.
        let before = full["properties"]["scope"]["description"].as_str().unwrap();
        let after = adv["properties"]["scope"]["description"].as_str().unwrap();
        assert_eq!(
            after.split_once(':').unwrap().1,
            before.split_once(':').unwrap().1
        );
    }

    #[test]
    fn no_label_gap_remains() {
        assert_eq!(
            label_gap(),
            BTreeSet::new(),
            "a property labelled with hidden actions only is absent from DOC_HIDDEN: read R2 \
             (the spec's rule for which parameters leave) and add it to the table, or, if a \
             visible action reads it, give its description an entry in DOC_TEXT_EDITS that \
             relabels it and pin it here"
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
        let hidden: &[(&str, &[&str])] = &[("probe", &["from_id"])];

        let out = without_actions(
            json!({
                "required": ["action", "from_id"],
                "properties": {
                    "action": {"enum": ["find", "probe"]},
                    "from_id": {"description": "probe: source"},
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
    /// A text edit whose path is absent, whose description is not a string, or whose text is not
    /// found changes nothing and does not panic; one that applies replaces every occurrence.
    #[test]
    fn text_edits_on_odd_shapes_change_nothing() {
        use serde_json::json;
        let schema = json!({
            "properties": {
                "a": {"description": "x y x", "properties": {"b": {"description": "keep me"}}},
                "n": {"description": 7}
            }
        });
        let edits: &[(&str, &str, &str)] = &[
            ("missing", "x", "z"),
            ("n", "7", "8"),
            ("a.b", "absent text", "z"),
            ("a.nested.deep", "x", "z"),
            ("a", "x", "z"),
        ];
        let out = apply_text_edits(schema.clone(), edits);
        assert_eq!(out["properties"]["a"]["description"], json!("z y z"));
        assert_eq!(
            out["properties"]["a"]["properties"]["b"],
            schema["properties"]["a"]["properties"]["b"]
        );
        assert_eq!(out["properties"]["n"], schema["properties"]["n"]);
        assert_eq!(apply_text_edits(json!({}), edits), json!({}));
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
    /// The description at `path` (`prop` or `prop.sub`) of a `doc` schema, empty when absent.
    fn description_at(schema: &Value, path: &str) -> String {
        let pointer = format!(
            "/properties/{}/description",
            path.replace('.', "/properties/")
        );
        schema
            .pointer(&pointer)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// Every string `description` in `value`, with its JSON path, at any depth.
    fn collect_descriptions(value: &Value, path: &str, out: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    let here = format!("{path}/{key}");
                    match (key.as_str(), child) {
                        ("description", Value::String(text)) => out.push((here, text.clone())),
                        _ => collect_descriptions(child, &here, out),
                    }
                }
            }
            Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    collect_descriptions(child, &format!("{path}/{i}"), out);
                }
            }
            _ => {}
        }
    }

    /// Whether `text` names `param` as a parameter: a name with an underscore anywhere, a plain
    /// word (`merge`, `depth`) only in backticks, written `word=` or as a JSON key `"word":`.
    fn names_param(text: &str, param: &str) -> bool {
        if param.contains('_') {
            return text.contains(param);
        }
        let escaped = regex::escape(param);
        let pattern = format!(r#"`{escaped}`|(^|[^A-Za-z_]){escaped}=|"{escaped}"\s*:"#);
        regex::Regex::new(&pattern).unwrap().is_match(text)
    }
    /// `names_param` is the instrument behind
    /// `an_advertised_property_description_names_no_hidden_parameter`. It must see every form a
    /// description can use to name a parameter, and it must not see a word that only contains
    /// the name: an instrument that misses a form passes the description it should refuse.
    #[test]
    fn names_param_reads_each_form_a_description_can_use() {
        let named = [
            ("see the top-level `merge` property", "merge"),
            ("pass merge=true to patch", "merge"),
            (r#"send {"merge": true}"#, "merge"),
            (r#"send { "merge" : true }"#, "merge"),
            ("read include_events first", "include_events"),
        ];
        for (text, param) in named {
            assert!(names_param(text, param), "`{param}` is named in: {text}");
        }
        let not_named = [
            ("the merge of two rows", "merge"),
            ("a merged row", "merge"),
            ("unmerge=1", "merge"),
            (r#"send {"merged": true}"#, "merge"),
            ("depth of the tree", "depth"),
        ];
        for (text, param) in not_named {
            assert!(
                !names_param(text, param),
                "`{param}` is not named in: {text}"
            );
        }
    }

    /// Every substitution of `DOC_TEXT_EDITS` finds its text in the callable schema and leaves
    /// its replacement in the advertised one. A base description that someone rewords turns this
    /// red, so an edit cannot go stale without notice.
    #[test]
    fn every_text_edit_applies_to_the_callable_schema() {
        assert!(
            !DOC_TEXT_EDITS.is_empty(),
            "anti-vacuity: the table has entries"
        );
        let full = callable();
        let adv = advertised();
        for (path, from, to) in DOC_TEXT_EDITS {
            let base = description_at(&full, path);
            let shown = description_at(&adv, path);
            assert!(
                base.contains(from),
                "`{path}`: the callable description no longer contains {from:?}"
            );
            assert!(
                !shown.contains(from),
                "`{path}`: the advertised description still contains {from:?}"
            );
            assert!(
                shown.contains(to),
                "`{path}`: the advertised description lacks {to:?}"
            );
            assert_ne!(base, shown, "`{path}` reads the same in both schemas");
        }
    }

    /// A parameter that left the schema must not be named as a parameter by a property
    /// description that stays: the reader looks for it and finds nothing. A new description that
    /// does this is fixed with an entry in `DOC_TEXT_EDITS`. The scope is the property
    /// descriptions of the input schema. The tool-level description names every action, hidden
    /// ones included, on purpose (`tool_descriptions_name_every_action_they_claim_to_enumerate`
    /// in `src/server.rs`), and hidden action names in property prose are allowed: they say
    /// where a callable action is.
    #[test]
    fn an_advertised_property_description_names_no_hidden_parameter() {
        let mut seen = Vec::new();
        collect_descriptions(&advertised(), "", &mut seen);
        assert!(
            seen.len() > 20,
            "anti-vacuity: the walk reached the descriptions, found {}",
            seen.len()
        );
        for (path, text) in &seen {
            for param in table_params() {
                assert!(
                    !names_param(text, &param),
                    "{path} names the hidden parameter `{param}`: {text}"
                );
            }
        }
    }
}
