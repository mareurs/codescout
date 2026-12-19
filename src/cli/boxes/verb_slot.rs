//! The verb slot: a status word, a read word or an entry key typed where the verb goes, read as the
//! core verb that does what the call meant.
//!
//! [`apply`] runs in `moved` right after [`super::natural::apply`], and only when that read no
//! natural verb, so a natural verb of the collection's types keeps its reading. A core verb and a
//! script of the collection (or of its box) with the same name always win: the call stays as typed.
//! Otherwise, in order:
//!
//! 1. a terminal status of the collection, or an alias of one (`status_aliases`), with an entry
//!    after it: `close <entry> <status>`, the declared status in the place of an alias. The entry
//!    is not looked up here: `close` refuses a missing or closed entry as it always does;
//! 2. a read word ([`READ_WORDS`]) with an entry after it: `show`;
//! 3. a readme word ([`README_WORDS`]) alone: the collection view, `codescout box <key>`;
//! 4. the key of an entry of the collection, archived ones included: `show <key>`.
//!
//! Rules 1 to 3 read the readme alone ([`readme_schema`]); only rule 4 loads the entries. Each
//! rewrite says what the verb was read as ([`Reading`]).

use std::path::Path;

use super::names::{self, Aim};
use super::natural::{entry_at, named, Reading};
use super::{core, scratch, BoxArgs};
use crate::librarian::lifecycle::collection::{load_collection_lenient, readme_schema, resolve};
use crate::librarian::lifecycle::schema::StatusClass;

/// The words an agent types for `show`.
pub(super) const READ_WORDS: [&str; 4] = ["read", "get", "view", "cat"];

/// The words an agent types for the view of a collection, `codescout box <key>`.
pub(super) const README_WORDS: [&str; 2] = ["readme", "--readme"];

/// `args` with a status word, a read word, a readme word or an entry key in the verb slot replaced
/// by the core call it means, and what it says about it. The call is returned as it came, with no
/// line, when it is the key-less form or a scratch call, it has no key or no verb, its verb is a
/// core verb, its key is not one collection, or that collection or its box has a script of the
/// verb's name; and when none of the four rules of the module doc fits it. A core verb returns
/// before anything is read, a script verb before any entry is; only rule 4 loads the entries.
pub(super) fn apply(mut args: BoxArgs, root: &Path) -> (BoxArgs, Option<Reading>) {
    if args.root_form || scratch::is_scratch(&args) {
        return (args, None);
    }
    let (Some(key), Some(verb)) = (args.key.clone(), args.verb.clone()) else {
        return (args, None);
    };
    if core::is_core(&verb) {
        return (args, None);
    }
    let Aim::Collection(collection) = names::aim(root, &key) else {
        return (args, None);
    };
    let Ok(address) = resolve(root, &collection) else {
        return (args, None);
    };
    let box_script = names::as_box_key(root, &key).and_then(|k| names::box_script(root, &k, &verb));
    if box_script.is_some() || names::script(root, Some(&address), &verb).is_some() {
        return (args, None);
    }
    let entry = entry_at(&args.args);
    let said = |note: String| Some(Reading { note, usage: None });

    // 1. A status word: `close` for a terminal one, nothing for any other.
    let schema = readme_schema(root, &address);
    if let Some((status, _)) = schema.as_ref().and_then(|s| s.status_named(&verb)) {
        let terminal = schema.as_ref().and_then(|s| s.statuses.get(status));
        let Some(at) = entry.filter(|_| terminal == Some(&StatusClass::Terminal)) else {
            return (args, None);
        };
        let note = format!(
            "read `{verb}` as `close {} {status}`",
            named(&args.args[at])
        );
        args.args.insert(at + 1, status.to_string());
        args.verb = Some("close".to_string());
        return (args, said(note));
    }
    // 2. A read word with its entry.
    if READ_WORDS.contains(&verb.as_str()) {
        if entry.is_none() {
            return (args, None);
        }
        args.verb = Some("show".to_string());
        return (args, said(format!("read `{verb}` as `show`")));
    }
    // 3. A readme word alone: the view of the collection. Its `--json` is the call's flag, where
    // the parser puts a `--json` typed right after the key.
    if README_WORDS.contains(&verb.as_str()) {
        if args.args.iter().any(|a| a != "--json") {
            return (args, None);
        }
        args.json |= !args.args.is_empty();
        args.args.clear();
        args.verb = None;
        return (
            args,
            said(format!("read `{verb}` as `codescout box {key}`")),
        );
    }
    // 4. The exact key of an entry, archived ones included.
    let is_key = load_collection_lenient(root, &address.to_string())
        .is_ok_and(|loaded| loaded.node().entries.iter().any(|e| e.key.as_str() == verb));
    if !is_key {
        return (args, None);
    }
    args.args.insert(0, verb.clone());
    args.verb = Some("show".to_string());
    (args, said(format!("read `{verb}` as `show {verb}`")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A legacy ledger with a status of each class and an alias of each: `done` names the terminal
    /// `fixed`, `parked` the open `taken`.
    const L: &str = "title: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, taken: open, fixed: terminal, dropped: terminal}\ninitial_status: open\nstatus_aliases: {done: fixed, parked: taken}\n";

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

    /// A temp directory with the box `l` and its one collection `l/l`, whose readme has `front`.
    fn repo_with(front: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "docs/boxes/l/readme.md",
            "---\nkind: box\ntitle: l\n---\n",
        );
        write(
            dir.path(),
            "docs/boxes/l/l/readme.md",
            &format!("---\n{front}---\n"),
        );
        dir
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The entry `key` of `l/l`, open; `archived` gives it an `archived:` line.
    fn entry(root: &Path, key: &str, archived: bool) {
        let archived = if archived {
            "archived: 2026-12-02\n"
        } else {
            ""
        };
        write(
            root,
            &format!("docs/boxes/l/l/{key}.md"),
            &format!(
                "---\nentry_kind: f\ntitle: An entry\nstatus: open\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n{archived}---\n"
            ),
        );
    }

    /// `apply` left the call as it came and said nothing.
    fn left_alone(root: &Path, typed: BoxArgs) {
        assert_eq!(apply(typed.clone(), root), (typed, None));
    }

    fn note(reading: Option<Reading>) -> Option<String> {
        reading.map(|r| {
            assert_eq!(r.usage, None, "a verb-slot reading has no usage");
            r.note
        })
    }

    // mutation: the status is not put after the entry, or `--json` is taken for the entry.
    #[test]
    fn a_terminal_status_as_the_verb_becomes_close() {
        let r = repo_with(L);
        let (out, reading) = apply(
            call("l/l", "fixed", &["x", "--text", "reason", "-"]),
            r.path(),
        );
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.args, ["x", "fixed", "--text", "reason", "-"]);
        assert_eq!(out.key.as_deref(), Some("l/l"));
        assert_eq!(
            note(reading).as_deref(),
            Some("read `fixed` as `close x fixed`")
        );

        let (out, _) = apply(call("l", "dropped", &["--json", "x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.args, ["--json", "x", "dropped"]);
        assert_eq!(out.key.as_deref(), Some("l"));

        // No entry where the entry belongs: a flag, a JSON object, nothing.
        for rest in [
            &["--text", "reason", "-", "x"][..],
            &[r#"{"reason":"why"}"#, "x"],
            &["--json"],
            &[],
        ] {
            left_alone(r.path(), call("l/l", "fixed", rest));
        }
    }

    // mutation: the alias is written, not its status; or the note names the alias as the status.
    #[test]
    fn an_alias_as_the_verb_becomes_close_with_its_status() {
        let r = repo_with(L);
        let (out, reading) = apply(call("l/l", "done", &["x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"));
        assert_eq!(out.args, ["x", "fixed"]);
        assert_eq!(
            note(reading).as_deref(),
            Some("read `done` as `close x fixed`")
        );
    }

    // mutation: any status, or any alias, becomes `close`.
    #[test]
    fn a_non_terminal_status_as_the_verb_is_left_alone() {
        let r = repo_with(L);
        for verb in ["open", "taken", "parked"] {
            left_alone(r.path(), call("l/l", verb, &["x"]));
        }
    }

    // mutation: a title word or a key prefix is taken for the key; or the key is not put first.
    #[test]
    fn an_entry_key_as_the_verb_becomes_show() {
        let r = repo_with(L);
        entry(r.path(), "2026-12-01-an-entry", false);
        let (out, reading) = apply(call("l/l", "2026-12-01-an-entry", &["--full"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("show"));
        assert_eq!(out.args, ["2026-12-01-an-entry", "--full"]);
        assert_eq!(
            note(reading).as_deref(),
            Some("read `2026-12-01-an-entry` as `show 2026-12-01-an-entry`")
        );
        for word in ["2026-12-01-an", "entry", "an-entry"] {
            left_alone(r.path(), call("l/l", word, &[]));
        }
    }

    // mutation: the archived entries are left out of the lookup.
    #[test]
    fn an_archived_entry_key_as_the_verb_becomes_show() {
        let r = repo_with(L);
        entry(r.path(), "2026-11-01-gone", true);
        let (out, reading) = apply(call("l/l", "2026-11-01-gone", &[]), r.path());
        assert_eq!(out.verb.as_deref(), Some("show"));
        assert_eq!(out.args, ["2026-11-01-gone"]);
        assert_eq!(
            note(reading).as_deref(),
            Some("read `2026-11-01-gone` as `show 2026-11-01-gone`")
        );
    }

    // mutation: a read word with no entry becomes `show`, or one of the words is left out.
    #[test]
    fn a_read_word_becomes_show() {
        let r = repo_with(L);
        for word in READ_WORDS {
            let (out, reading) = apply(call("l/l", word, &["x", "--full"]), r.path());
            assert_eq!(out.verb.as_deref(), Some("show"), "{word}");
            assert_eq!(out.args, ["x", "--full"], "{word}");
            let said = format!("read `{word}` as `show`");
            assert_eq!(note(reading).as_deref(), Some(said.as_str()));
            for rest in [&[][..], &["--full", "x"], &["--json"]] {
                left_alone(r.path(), call("l/l", word, rest));
            }
        }
    }

    // mutation: the `--json` of the call is dropped, or a readme word with an argument is rewritten.
    #[test]
    fn readme_as_the_verb_prints_the_collection_view() {
        let r = repo_with(L);
        for word in README_WORDS {
            for (rest, json) in [(&[][..], false), (&["--json"], true)] {
                let (out, reading) = apply(call("l/l", word, rest), r.path());
                assert_eq!(out.verb, None, "{word}");
                assert!(out.args.is_empty(), "{word}: {out:?}");
                assert_eq!(out.json, json, "{word}");
                assert_eq!(out.key.as_deref(), Some("l/l"));
                let said = format!("read `{word}` as `codescout box l/l`");
                assert_eq!(note(reading).as_deref(), Some(said.as_str()));
            }
            left_alone(r.path(), call("l/l", word, &["x"]));
        }
    }

    // mutation: the core check comes after the status check, so an alias named like a core verb
    // takes the verb over.
    #[test]
    fn a_core_verb_is_never_rewritten() {
        let r = repo_with(
            "title: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\nstatus_aliases: {list: fixed, show: fixed, find: fixed}\n",
        );
        entry(r.path(), "2026-12-01-an-entry", false);
        for (verb, rest) in [
            ("list", &["2026-12-01-an-entry"][..]),
            ("show", &["2026-12-01-an-entry"]),
            ("find", &["x"]),
            ("close", &["2026-12-01-an-entry", "fixed"]),
        ] {
            left_alone(r.path(), call("l/l", verb, rest));
        }
    }

    // mutation: the script check is dropped, or it looks only at the collection's scripts and not
    // at the box's.
    #[test]
    fn a_collection_script_of_the_same_name_wins() {
        let r = repo_with(L);
        entry(r.path(), "2026-12-01-an-entry", false);
        write(
            r.path(),
            "docs/boxes/l/l/scripts/read.py",
            "\"\"\"Mine.\"\"\"\n",
        );
        write(
            r.path(),
            "docs/boxes/l/l/scripts/fixed.py",
            "\"\"\"Mine.\"\"\"\n",
        );
        write(
            r.path(),
            "docs/boxes/l/scripts/view.py",
            "\"\"\"Ours.\"\"\"\n",
        );
        write(
            r.path(),
            "docs/boxes/l/l/scripts/2026-12-01-an-entry.py",
            "\"\"\"Odd.\"\"\"\n",
        );
        for (key, verb) in [
            ("l/l", "read"),
            ("l/l", "fixed"),
            ("l", "view"),
            ("l/l", "2026-12-01-an-entry"),
        ] {
            left_alone(r.path(), call(key, verb, &["x"]));
        }
        // A word with no script of its name is still read.
        let (out, _) = apply(call("l/l", "get", &["x"]), r.path());
        assert_eq!(out.verb.as_deref(), Some("show"));
    }

    // mutation: the key is not checked to be one collection.
    #[test]
    fn a_key_that_is_no_one_collection_is_left_alone() {
        let r = repo_with(L);
        write(
            r.path(),
            "docs/boxes/l/m/readme.md",
            &format!("---\n{L}---\n"),
        );
        left_alone(r.path(), call("l", "fixed", &["x"]));
        left_alone(r.path(), call("nowhere", "fixed", &["x"]));
        let mut typed = call("l/l", "fixed", &["x"]);
        typed.root_form = true;
        left_alone(r.path(), typed);
        let typed = BoxArgs {
            verb: None,
            ..call("l/l", "x", &[])
        };
        left_alone(r.path(), typed);
    }

    // mutation: `apply` reads a word typed after `scratch` against a collection of the checkout.
    #[test]
    fn a_scratch_call_is_left_to_the_scratch_box() {
        let r = tempfile::tempdir().unwrap();
        write(
            r.path(),
            "docs/boxes/s/readme.md",
            "---\nkind: box\ntitle: s\n---\n",
        );
        write(
            r.path(),
            "docs/boxes/s/scratch/readme.md",
            &format!("---\n{L}---\n"),
        );
        left_alone(r.path(), call("scratch", "fixed", &["x"]));
    }
}
