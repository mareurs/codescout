//! Which actions read a parameter of the `doc` schema.
//!
//! A property description of the schema opens each sentence that is about some actions with a
//! label: `find: shortcut eq-filter on kind. create: artifact kind`, or `create/update: ...` for
//! several actions at once. [`label_actions`] reads those labels, so a help text can list the
//! parameters of one action without a second table that could drift from the schema.

/// Every action that a label of `description` names, in the order the labels appear, once each.
///
/// A label opens a sentence: it stands at the start of the text or after `. ` or `; `, reads
/// `name` or `name/name/...`, and ends with a colon and a space. A label counts only when every
/// name in it is one of `actions`, so `Note: ...` or `Operation to perform. get = ...` name nothing.
pub(crate) fn label_actions(description: &str, actions: &[&str]) -> Vec<String> {
    let mut starts = vec![0usize];
    starts.extend(
        description
            .match_indices(". ")
            .chain(description.match_indices("; "))
            .map(|(i, sep)| i + sep.len()),
    );
    starts.sort_unstable();
    starts.dedup();
    let mut named: Vec<String> = Vec::new();
    for start in starts {
        let Some((label, after)) = description[start..].split_once(':') else {
            continue;
        };
        if !after.starts_with(char::is_whitespace) {
            continue;
        }
        let names: Vec<&str> = label.split('/').collect();
        if !names.iter().all(|n| actions.contains(n)) {
            continue;
        }
        for name in names {
            if !named.iter().any(|a| a == name) {
                named.push(name.to_string());
            }
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::tools::{artifact::Artifact, Tool};

    #[test]
    fn every_label_segment_counts() {
        let d = "find: shortcut eq-filter on kind. create: artifact kind (spec/plan)";
        assert_eq!(label_actions(d, &["find", "create"]), ["find", "create"]);
    }

    #[test]
    fn a_slash_label_names_each_action() {
        let d = "find: x. create/update: y";
        assert_eq!(
            label_actions(d, &["find", "create", "update"]),
            ["find", "create", "update"]
        );
    }

    #[test]
    fn a_word_that_is_not_an_action_is_not_a_label() {
        let actions = ["find", "get"];
        assert!(label_actions("Note: see find", &actions).is_empty());
        assert!(label_actions("Operation to perform. get = read a document.", &actions).is_empty());
    }

    #[test]
    fn a_repeated_action_is_listed_once() {
        assert_eq!(
            label_actions("find: a. find/get: b", &["find", "get"]),
            ["find", "get"]
        );
    }

    /// F-2 of the session log: `kind`, `title` and `body` open with a `find:` or `create:` label and
    /// carry `create` later in the text; a reader of the first label only would drop them.
    #[test]
    fn every_doc_property_but_action_is_labelled() {
        let schema = Artifact.input_schema();
        let actions: Vec<String> = schema["properties"]["action"]["enum"]
            .as_array()
            .expect("the action enum")
            .iter()
            .map(|v| v.as_str().expect("an action name").to_string())
            .collect();
        let actions: Vec<&str> = actions.iter().map(String::as_str).collect();
        assert!(actions.len() >= 18, "anti-vacuity: {actions:?}");
        let props = schema["properties"].as_object().expect("the properties");
        for (name, prop) in props {
            if name == "action" {
                continue;
            }
            let description = prop["description"].as_str().unwrap_or("");
            let named = label_actions(description, &actions);
            assert!(!named.is_empty(), "`{name}` names no action: {description}");
        }
        for name in ["kind", "title", "body"] {
            let named = label_actions(props[name]["description"].as_str().unwrap(), &actions);
            assert!(named.iter().any(|a| a == "create"), "`{name}`: {named:?}");
        }
    }
}
