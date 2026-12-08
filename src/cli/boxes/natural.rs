//! Natural verbs: the `fix`, `take`, `block` and the like of a typed collection, read as the core
//! verb that makes the same write.
//!
//! The types a collection names map each natural verb to a target status. [`apply`] rewrites such
//! a call once, before the dispatch reads it, as [`super::roles::apply`] does: a terminal target is
//! `close <entry> <status>`, any other `edit <entry> --status <status>`. The rewritten call is
//! checked as that core verb checks it and by nothing else, so a status the type of the entry's
//! kind does not hold, or one that needs a `revisit_by`, is refused there.

use std::path::Path;

use super::names::{self, Aim};
use super::write::is_json_arg;
use super::{core, BoxArgs};
use crate::librarian::lifecycle::collection::load_collection;
use crate::librarian::lifecycle::schema::StatusClass;

/// `args` with a natural verb of its collection replaced by the core verb. A call is returned as it
/// came when it is the key-less form, its verb is a core verb, its key is not one collection, that
/// collection's types do not have the verb, or no entry is where the entry belongs: the first
/// argument, `--json` aside. A flag or a JSON object in that place is no entry, and a status put
/// after it would be read as the flag's value or as the entry.
pub(super) fn apply(mut args: BoxArgs, root: &Path) -> BoxArgs {
    if args.root_form {
        return args;
    }
    let (Some(key), Some(verb)) = (args.key.as_deref(), args.verb.as_deref()) else {
        return args;
    };
    if core::is_core(verb) {
        return args;
    }
    let entry = args.args.iter().position(|a| a != "--json");
    let Some(at) =
        entry.filter(|&at| !args.args[at].starts_with('-') && !is_json_arg(&args.args[at]))
    else {
        return args;
    };
    let Some((status, class)) = target(root, key, verb) else {
        return args;
    };
    let (verb, added) = if class == StatusClass::Terminal {
        ("close", vec![status])
    } else {
        ("edit", vec!["--status".to_string(), status])
    };
    args.verb = Some(verb.to_string());
    args.args.splice(at + 1..at + 1, added);
    args
}

/// The status the natural verb `verb` moves an entry to in the collection `key` names, with the
/// class of that status. `None` when `key` is not one collection that loads, or its types do not
/// have the verb.
fn target(root: &Path, key: &str, verb: &str) -> Option<(String, StatusClass)> {
    let Aim::Collection(collection) = names::aim(root, key) else {
        return None;
    };
    let loaded = load_collection(root, &collection).ok()?;
    let node = loaded
        .tree
        .collections
        .iter()
        .find(|c| c.dir == loaded.dir)?;
    let status = node.schema.verbs.get(verb)?;
    let class = *node.schema.statuses.get(status)?;
    Some((status.clone(), class))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::types::core_types;

    const BUGS: &str = "title: Bugs\nlifetime: ledger\ntype: bug\n";
    const LEGACY_BUGS_README: &str =
        "title: Bugs\nlifetime: ledger\nentry_kinds: [bug]\nstatuses: {open: open, taken: open, fixed: terminal}\ninitial_status: open\n";

    fn call(key: &str, verb: &str, rest: &[&str]) -> BoxArgs {
        BoxArgs {
            key: Some(key.into()),
            verb: Some(verb.into()),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        }
    }

    /// A temp directory with the collection `address` whose readme has the frontmatter `front`.
    fn repo_with(address: &str, front: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        add_collection(dir.path(), address, front);
        dir
    }

    fn add_collection(root: &Path, address: &str, front: &str) {
        let (box_key, _) = address.split_once('/').unwrap();
        let boxed = root.join(format!("docs/boxes/{box_key}"));
        std::fs::create_dir_all(&boxed).unwrap();
        std::fs::write(
            boxed.join("readme.md"),
            format!("---\nkind: box\ntitle: {box_key}\n---\n"),
        )
        .unwrap();
        let collection = root.join(format!("docs/boxes/{address}"));
        std::fs::create_dir_all(&collection).unwrap();
        std::fs::write(collection.join("readme.md"), format!("---\n{front}---\n")).unwrap();
    }

    #[test]
    fn fix_on_a_bug_ledger_becomes_close_fixed() {
        let r = repo_with("bugs/bugs", BUGS);
        let out = apply(
            call(
                "bugs/bugs",
                "fix",
                &["2026-12-08-x", "--text", "reason", "-"],
            ),
            r.path(),
        );
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.args, ["2026-12-08-x", "fixed", "--text", "reason", "-"]);
        assert_eq!(out.key.as_deref(), Some("bugs/bugs"));
    }

    #[test]
    fn take_becomes_edit_status_because_taken_is_not_terminal() {
        let r = repo_with("bugs/bugs", BUGS);
        let out = apply(call("bugs/bugs", "take", &["2026-12-08-x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("edit"));
        assert_eq!(out.args, ["2026-12-08-x", "--status", "taken"]);
    }

    #[test]
    fn a_status_that_needs_a_date_is_an_edit_that_keeps_the_json() {
        let r = repo_with("work/tasks", "title: Tasks\nlifetime: ledger\ntype: task\n");
        let json = r#"{"fields":{"revisit_by":"2099-01-01"}}"#;
        let out = apply(call("work/tasks", "block", &["x", json]), r.path());
        assert_eq!(out.verb.as_deref(), Some("edit"));
        assert_eq!(out.args, ["x", "--status", "blocked", json]);
    }

    // mutation: the entry is taken to be `args[0]` even when that is `--json`.
    #[test]
    fn json_before_the_entry_stays_before_it() {
        let r = repo_with("bugs/bugs", BUGS);
        let out = apply(call("bugs/bugs", "fix", &["--json", "x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.args, ["--json", "x", "fixed"]);
    }

    // mutation: any first argument is taken as the entry.
    #[test]
    fn a_flag_or_a_json_object_in_the_place_of_the_entry_is_left_alone() {
        let r = repo_with("bugs/bugs", BUGS);
        for rest in [
            &["--tag", "x"][..],
            &["--text", "reason", "-", "x"],
            &[r#"{"text":"why"}"#, "x"],
            &["--json"],
        ] {
            let typed = call("bugs/bugs", "take", rest);
            assert_eq!(apply(typed.clone(), r.path()), typed);
        }
    }

    #[test]
    fn a_legacy_collection_is_never_rewritten() {
        let r = repo_with("bugs/bugs", LEGACY_BUGS_README);
        let typed = call("bugs/bugs", "fix", &["2026-12-08-x"]);
        assert_eq!(apply(typed.clone(), r.path()), typed);
    }

    #[test]
    fn a_verb_with_no_entry_is_left_for_the_refusal() {
        let r = repo_with("bugs/bugs", BUGS);
        let typed = call("bugs/bugs", "fix", &[]);
        assert_eq!(apply(typed.clone(), r.path()), typed);
    }

    #[test]
    fn a_verb_the_types_do_not_have_is_left_alone() {
        let r = repo_with("bugs/bugs", BUGS);
        let typed = call("bugs/bugs", "block", &["x"]);
        assert_eq!(apply(typed.clone(), r.path()), typed);
    }

    // mutation: `apply` does not ask for `root_form`.
    #[test]
    fn the_key_less_form_is_left_alone() {
        let r = repo_with("bugs/bugs", BUGS);
        let mut typed = call("bugs/bugs", "fix", &["x"]);
        typed.root_form = true;
        assert_eq!(apply(typed.clone(), r.path()), typed);
    }

    // mutation: the key is loaded as typed, so a box key of one collection is not found.
    #[test]
    fn a_box_of_one_collection_has_its_verbs_and_a_box_of_several_does_not() {
        let r = repo_with("quality/issues", BUGS);
        let out = apply(call("quality", "fix", &["x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.key.as_deref(), Some("quality"));

        add_collection(
            r.path(),
            "quality/tasks",
            "title: Tasks\nlifetime: ledger\ntype: task\n",
        );
        let typed = call("quality", "fix", &["x"]);
        assert_eq!(apply(typed.clone(), r.path()), typed);
    }

    /// A rewritten call is refused only by the statuses of the entry's type. So a verb is refused on
    /// a kind that lacks it exactly while no type holds the target of a verb it does not have.
    #[test]
    fn a_type_that_holds_the_target_of_a_verb_has_that_verb() {
        for of in core_types() {
            for (verb, status) in &of.verbs {
                for other in core_types() {
                    if other.keys["statuses"].get(status).is_some() {
                        assert_eq!(
                            other.verbs.get(verb),
                            Some(status),
                            "{} holds `{status}`, the target of `{verb}` of {}",
                            other.name,
                            of.name
                        );
                    }
                }
            }
        }
    }
}
