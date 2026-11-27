//! The text help of `codescout call <tool> help [<action>]`.
//!
//! The help is built from the tool's input schema, so it cannot differ from what the tool takes:
//! the action list is the schema's `action` enum, and the parameters of an action are the
//! properties whose description labels name it (see
//! [`crate::librarian::tools::schema_labels::label_actions`]). The schema has no per-action list of
//! required parameters, so the help does not mark any as required.

use crate::librarian::tools::schema_labels::label_actions;
use serde_json::Value;

/// The help text and exit code for `tool`, whose input schema is `schema`.
///
/// - `action` is `None`: the action list, one line per action with the parameters its labels name.
/// - `action` is one of the schema's actions: that action's parameters, with type, allowed values
///   and description. Required parameters are not marked: the schema holds no such list.
/// - any other `action`: exit code 2 and the list of actions.
///
/// Parameters come in the order of the schema's `properties` object.
pub(crate) fn render(tool: &str, schema: &Value, action: Option<&str>) -> (i32, String) {
    let names: Vec<&str> = schema["properties"]["action"]["enum"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let params_of = |action: &str| -> Vec<(&String, &Value)> {
        schema["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(name, prop)| {
                name.as_str() != "action"
                    && label_actions(prop["description"].as_str().unwrap_or(""), &names)
                        .iter()
                        .any(|a| a == action)
            })
            .collect()
    };
    match action {
        None => {
            let mut text = format!(
                "codescout call {tool}: {} actions. codescout call {tool} help <action> lists one \
                 action's parameters.\n",
                names.len()
            );
            for a in &names {
                let params: Vec<&str> = params_of(a).iter().map(|(n, _)| n.as_str()).collect();
                text.push_str(&format!("  {a}  {}\n", params.join(", ")));
            }
            (0, text)
        }
        Some(a) if names.contains(&a) => {
            let mut text = format!(
                "{a}: parameters (required ones are not marked: the schema has no per-action \
                 required list)\n"
            );
            for (name, prop) in params_of(a) {
                let kind = prop["type"].as_str().unwrap_or("any");
                let allowed = prop["enum"]
                    .as_array()
                    .map(|v| {
                        let v: Vec<&str> = v.iter().filter_map(Value::as_str).collect();
                        format!(" one of: {}", v.join(", "))
                    })
                    .unwrap_or_default();
                let description = prop["description"].as_str().unwrap_or("");
                text.push_str(&format!("  {name} ({kind}){allowed}: {description}\n"));
            }
            (0, text)
        }
        Some(a) => (
            2,
            format!(
                "unknown action '{a}' — expected one of: {}\n",
                names.join(", ")
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::tools::{artifact::Artifact, Tool};

    fn doc() -> (i32, serde_json::Value) {
        (0, Artifact.input_schema())
    }

    fn actions(schema: &serde_json::Value) -> usize {
        schema["properties"]["action"]["enum"]
            .as_array()
            .map_or(0, Vec::len)
    }

    #[test]
    fn lists_every_action_with_its_parameters() {
        let (_, schema) = doc();
        let (code, text) = render("doc", &schema, None);
        assert_eq!(code, 0, "{text}");
        let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("  ")).collect();
        assert!(actions(&schema) >= 17, "anti-vacuity");
        assert_eq!(
            lines.len(),
            actions(&schema),
            "one line per action:\n{text}"
        );
        let create = lines
            .iter()
            .find(|l| l.trim_start().starts_with("create "))
            .expect("a create line");
        for param in ["kind", "title", "body", "rel_path"] {
            assert!(create.contains(param), "`create` lacks `{param}`: {create}");
        }
        assert!(text.starts_with("codescout call doc:"), "{text}");
    }

    #[test]
    fn one_action_lists_its_parameters_with_enum_values() {
        let (_, schema) = doc();
        let (code, text) = render("doc", &schema, Some("get"));
        assert_eq!(code, 0, "{text}");
        assert!(text.starts_with("get: parameters"), "{text}");
        assert!(text.contains("  id (string)"), "{text}");
        let links = text
            .lines()
            .find(|l| l.contains("links_direction"))
            .expect("`get` reads links_direction");
        assert!(links.contains("one of:"), "{links}");
        assert!(
            text.contains("required ones are not marked"),
            "the help says it does not mark required parameters:\n{text}"
        );
    }

    #[test]
    fn unknown_action_exits_2_and_lists_the_actions() {
        let (_, schema) = doc();
        let (code, text) = render("doc", &schema, Some("frob"));
        assert_eq!(code, 2, "{text}");
        assert!(text.contains("unknown action 'frob'"), "{text}");
        assert!(text.contains("expected one of: find, get"), "{text}");
    }
}
