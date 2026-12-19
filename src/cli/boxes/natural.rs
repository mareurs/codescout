//! Natural verbs: the `fix`, `take`, `block` and the like of a typed collection, read as the core
//! verb that makes the same write.
//!
//! The types a collection names map each natural verb to a target status. [`apply`] rewrites such
//! a call once, before the dispatch reads it, as [`super::roles::apply`] does: a terminal target is
//! `close <entry> <status>`, any other `edit <entry> --status <status>`, and the answer says which
//! one it was read as. The rewritten call is checked as that core verb checks it and by nothing
//! else, so a status the type of the entry's kind does not hold, or one that needs a revisit
//! (`revisit_by` or `revisit_when`) given without one, is refused there. A natural verb that names no entry is not rewritten: its refusal and its help
//! show [`usage`].

use std::path::Path;

use super::names::{self, Aim};
use super::read::clipped;
use super::write::is_json_arg;
use super::{core, BoxArgs};
use crate::librarian::lifecycle::collection::resolve;
use crate::librarian::lifecycle::schema::StatusClass;

/// What a rewritten natural verb says about itself: the line that says what it was read as, and
/// the usage of the verb when its target status needs a revisit, which a refusal of the
/// rewritten call shows ([`super::with_reading`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reading {
    pub note: String,
    pub usage: Option<String>,
}

/// `args` with a natural verb of its collection replaced by the core verb, and what it says about
/// it ([`Reading`]). A call is returned as it came, with no line, when it is the key-less form,
/// its verb is a core verb, its key is not one collection, that collection's types do not have the
/// verb, or no entry is where the entry belongs: the first argument, `--json` aside. A flag or a
/// JSON object in that place is no entry, and a status put after it would be read as the flag's
/// value or as the entry.
pub(super) fn apply(mut args: BoxArgs, root: &Path) -> (BoxArgs, Option<Reading>) {
    if args.root_form {
        return (args, None);
    }
    let (Some(key), Some(verb)) = (args.key.as_deref(), args.verb.as_deref()) else {
        return (args, None);
    };
    if core::is_core(verb) {
        return (args, None);
    }
    let Some(at) = entry_at(&args.args) else {
        return (args, None);
    };
    let Some((address, status, class)) = target(root, key, verb) else {
        return (args, None);
    };
    let (core_verb, added) = core_call(&status, class);
    let named = named(&args.args[at]);
    let note = format!("read `{verb}` as `{core_verb} {named} {}`", added.join(" "));
    let usage = class
        .needs_revisit()
        .then(|| usage(&address, verb, &status, class));
    args.verb = Some(core_verb.to_string());
    args.args.splice(at + 1..at + 1, added);
    (args, Some(Reading { note, usage }))
}

/// Where the entry of a call stands in its arguments `args`: the first one that is not `--json`,
/// when it is no flag and no JSON object. `None` when no entry is there.
pub(super) fn entry_at(args: &[String]) -> Option<usize> {
    args.iter()
        .position(|a| a != "--json")
        .filter(|&at| !args[at].starts_with('-') && !is_json_arg(&args[at]))
}

/// The entry `word` as a note names it: clipped to one line, and quoted when it holds a space.
pub(super) fn named(word: &str) -> String {
    let named = clipped(word);
    if named.contains(char::is_whitespace) {
        format!("{named:?}")
    } else {
        named
    }
}

/// The core verb that moves an entry to `status`, and the arguments it takes after the entry.
fn core_call(status: &str, class: StatusClass) -> (&'static str, Vec<String>) {
    if class == StatusClass::Terminal {
        ("close", vec![status.to_string()])
    } else {
        ("edit", vec!["--status".to_string(), status.to_string()])
    }
}

/// How the natural verb `verb` of the collection `address` is called, and the core call it is read
/// as: what a call that named no entry is refused with, and what its help answers. A status that
/// needs a revisit shows how to give it: the event (`revisit_when`) or a date (`revisit_by`).
pub(super) fn usage(address: &str, verb: &str, status: &str, class: StatusClass) -> String {
    let rest = if class.needs_revisit() {
        r#"'{"fields":{"revisit_when":"<the event>"}}' or '{"fields":{"revisit_by":"YYYY-MM-DD"}}'"#
    } else {
        "…"
    };
    let (core_verb, added) = core_call(status, class);
    format!(
        "codescout box {address} {verb} <entry> {rest} (read as `{core_verb} <entry> {}`)",
        added.join(" ")
    )
}

/// The address of the collection `key` names, the status the natural verb `verb` moves an entry to
/// there, and the class of that status. `None` when `key` is not one collection, or its types do
/// not have the verb. Only the readme is read.
fn target(root: &Path, key: &str, verb: &str) -> Option<(String, String, StatusClass)> {
    let Aim::Collection(collection) = names::aim(root, key) else {
        return None;
    };
    let address = resolve(root, &collection).ok()?;
    let (status, class) = names::natural_verbs(root, &address).remove(verb)?;
    Some((address.to_string(), status, class))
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
        let (out, _) = apply(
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
        let (out, _) = apply(call("bugs/bugs", "take", &["2026-12-08-x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("edit"));
        assert_eq!(out.args, ["2026-12-08-x", "--status", "taken"]);
    }

    #[test]
    fn a_status_that_needs_a_date_is_an_edit_that_keeps_the_json() {
        let r = repo_with("work/tasks", "title: Tasks\nlifetime: ledger\ntype: task\n");
        let json = r#"{"fields":{"revisit_by":"2099-01-01"}}"#;
        let (out, _) = apply(call("work/tasks", "block", &["x", json]), r.path());
        assert_eq!(out.verb.as_deref(), Some("edit"));
        assert_eq!(out.args, ["x", "--status", "blocked", json]);
    }

    // mutation: the entry is taken to be `args[0]` even when that is `--json`.
    #[test]
    fn json_before_the_entry_stays_before_it() {
        let r = repo_with("bugs/bugs", BUGS);
        let (out, _) = apply(call("bugs/bugs", "fix", &["--json", "x"]), r.path());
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
            assert_eq!(apply(typed.clone(), r.path()), (typed, None));
        }
    }

    #[test]
    fn a_legacy_collection_is_never_rewritten() {
        let r = repo_with("bugs/bugs", LEGACY_BUGS_README);
        let typed = call("bugs/bugs", "fix", &["2026-12-08-x"]);
        assert_eq!(apply(typed.clone(), r.path()), (typed, None));
    }

    #[test]
    fn a_verb_with_no_entry_is_left_for_the_refusal() {
        let r = repo_with("bugs/bugs", BUGS);
        let typed = call("bugs/bugs", "fix", &[]);
        assert_eq!(apply(typed.clone(), r.path()), (typed, None));
    }

    #[test]
    fn a_verb_the_types_do_not_have_is_left_alone() {
        let r = repo_with("bugs/bugs", BUGS);
        let typed = call("bugs/bugs", "block", &["x"]);
        assert_eq!(apply(typed.clone(), r.path()), (typed, None));
    }

    // mutation: `apply` does not ask for `root_form`.
    #[test]
    fn the_key_less_form_is_left_alone() {
        let r = repo_with("bugs/bugs", BUGS);
        let mut typed = call("bugs/bugs", "fix", &["x"]);
        typed.root_form = true;
        assert_eq!(apply(typed.clone(), r.path()), (typed, None));
    }

    // mutation: the key is loaded as typed, so a box key of one collection is not found.
    #[test]
    fn a_box_of_one_collection_has_its_verbs_and_a_box_of_several_does_not() {
        let r = repo_with("quality/issues", BUGS);
        let (out, _) = apply(call("quality", "fix", &["x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.key.as_deref(), Some("quality"));

        add_collection(
            r.path(),
            "quality/tasks",
            "title: Tasks\nlifetime: ledger\ntype: task\n",
        );
        let typed = call("quality", "fix", &["x"]);
        assert_eq!(apply(typed.clone(), r.path()), (typed, None));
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

    // mutation: the note names `<entry>` instead of the entry, or the wrong core verb.
    #[test]
    fn a_rewrite_says_what_the_verb_was_read_as() {
        let r = repo_with("bugs/bugs", BUGS);
        for (verb, rest, said) in [
            (
                "fix",
                &["2026-12-08-x"][..],
                "read `fix` as `close 2026-12-08-x fixed`",
            ),
            (
                "take",
                &["--json", "x"],
                "read `take` as `edit x --status taken`",
            ),
            (
                "fix",
                &["two words"],
                "read `fix` as `close \"two words\" fixed`",
            ),
        ] {
            let (_, reading) = apply(call("bugs/bugs", verb, rest), r.path());
            assert_eq!(reading.map(|r| r.note).as_deref(), Some(said));
        }
    }

    // mutation: the schema is read through the loader that refuses an unreadable entry file.
    #[test]
    fn an_unreadable_entry_file_does_not_take_the_verbs_away() {
        let r = repo_with("bugs/bugs", BUGS);
        std::fs::write(
            r.path().join("docs/boxes/bugs/bugs/2026-12-08-broken.md"),
            [0xff, 0xfe, 0x00, 0xff],
        )
        .unwrap();
        assert!(
            crate::librarian::lifecycle::collection::load_collection(r.path(), "bugs/bugs")
                .is_err(),
            "the fixture's entry file is unreadable"
        );
        let (out, _) = apply(call("bugs/bugs", "fix", &["x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"));
    }
}
