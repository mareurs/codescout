//! The verb slot: a status word, a read word or an entry key typed where the verb goes, read as the
//! core verb that does what the call meant.
//!
//! [`apply`] runs in `moved` right after [`super::natural::apply`], and only when that read no
//! natural verb, so a natural verb of the collection's types keeps its reading. A core verb and a
//! script of the collection (or of its box) with the same name always win: the call stays as typed.
//! Otherwise, in order:
//!
//! 1. a terminal status of the collection, or an alias of one (`status_aliases`), with an entry
//!    after it: `close <entry> <status>`, the declared status in the place of an alias. Only the
//!    form `<status> <entry> [--text [<field>] <source> | <JSON>]` is read, `--json` anywhere
//!    ([`one_form`]): more words after the entry could be the reason or a title of several
//!    words, so that call is left as it came. A status that is not
//!    terminal leaves the call as it came too. The entry is not looked up here: `close` refuses a
//!    missing or closed entry as it always does;
//! 2. a read word ([`READ_WORDS`]) with an entry after it: `show`;
//! 3. a readme word ([`README_WORDS`]) alone: the collection view, `codescout box <key>`;
//! 4. the key of an entry of the collection, archived ones included: `show <key>`.
//!
//! Rules 1 to 3 read the readme alone ([`readme_schema`]); only rule 4 loads the entries. Each
//! rewrite says what the verb was read as ([`Reading`]).
//!
//! `codescout box scratch` takes rule 1 for `done` and `dropped`, 2, and 3 with its `list` view
//! here, so its usage row names the core verb as the collections' does. Its rule 4, the key of an
//! entry of the session's scratch box, needs the session, which `moved` does not have: `run` reads
//! it right after `moved` ([`scratch::entry_key_as_show`]), before the row is built, so that row
//! names `show` too.

use std::path::Path;

use super::names::{self, Aim};
use super::natural::{entry_at, named, Reading};
use super::write::is_json_arg;
use super::{core, scratch, BoxArgs};
use crate::librarian::lifecycle::collection::{load_collection_lenient, readme_schema, resolve};
use crate::librarian::lifecycle::schema::StatusClass;

// The words an agent types for `show`, and those it types for the view of a collection,
// `codescout box <key>`: one list each, in the schema, which refuses them as status aliases.
pub(super) use crate::librarian::lifecycle::schema::{README_WORDS, READ_WORDS};

/// `args` with a status word, a read word, a readme word or an entry key in the verb slot replaced
/// by the core call it means, and what it says about it. The call is returned as it came, with no
/// line, when it is the key-less form, it has no key or no verb, its verb is a core verb, its key
/// is not one collection, or that collection or its box has a script of the verb's name; and when
/// none of the rules of the module doc fits it. A scratch call takes the scratch rules
/// ([`scratch_slot`]). A core verb returns before anything is read, a script verb before any entry
/// is; only rule 4 loads the entries.
pub(super) fn apply(args: BoxArgs, root: &Path) -> (BoxArgs, Option<Reading>) {
    if args.root_form {
        return (args, None);
    }
    let (Some(key), Some(verb)) = (args.key.clone(), args.verb.clone()) else {
        return (args, None);
    };
    if core::is_core(&verb) {
        return (args, None);
    }
    if scratch::is_scratch(&args) {
        return scratch_slot(args, &verb);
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

    // 1. A status word: `close` for a terminal one, nothing for any other.
    let schema = readme_schema(root, &address);
    if let Some((status, _)) = schema.as_ref().and_then(|s| s.status_named(&verb)) {
        let terminal = schema.as_ref().and_then(|s| s.statuses.get(status));
        if terminal != Some(&StatusClass::Terminal) {
            return (args, None);
        }
        return close(args, &verb, status, Target::Collection);
    }
    if READ_WORDS.contains(&verb.as_str()) {
        return show(args, &verb);
    }
    if README_WORDS.contains(&verb.as_str()) {
        return view(args, &verb, None, &format!("codescout box {key}"));
    }
    // 4. The exact key of an entry, archived ones included.
    let is_key = load_collection_lenient(root, &address.to_string())
        .is_ok_and(|loaded| loaded.node().entries.iter().any(|e| e.key.as_str() == verb));
    if !is_key {
        return (args, None);
    }
    let mut args = args;
    args.args.insert(0, verb.clone());
    args.verb = Some("show".to_string());
    (args, said(format!("read `{verb}` as `show {verb}`")))
}

/// The rules of `codescout box scratch` that need no session: rule 1 for `done` and `dropped`,
/// the terminal statuses of every scratch box, and rules 2 and 3, whose view is `list`. Rule 4
/// needs the session's box, which `moved` does not know: [`scratch::entry_key_as_show`].
fn scratch_slot(args: BoxArgs, verb: &str) -> (BoxArgs, Option<Reading>) {
    if matches!(verb, "done" | "dropped") {
        return close(args, verb, verb, Target::Scratch);
    }
    if READ_WORDS.contains(&verb) {
        return show(args, verb);
    }
    if README_WORDS.contains(&verb) {
        return view(args, verb, Some("list"), "codescout box scratch");
    }
    (args, None)
}

/// Rule 1: `close <entry> <status> <rest>` with the note, when the entry stands where it belongs
/// ([`entry_at`]) and what follows it is one form `close` reads in one way ([`one_form`]).
fn close(mut args: BoxArgs, verb: &str, status: &str, of: Target) -> (BoxArgs, Option<Reading>) {
    let Some(at) = entry_at(&args.args).filter(|&at| one_form(&args.args[at + 1..], of)) else {
        return (args, None);
    };
    let note = format!(
        "read `{verb}` as `close {} {status}`",
        named(&args.args[at])
    );
    args.args.insert(at + 1, status.to_string());
    args.verb = Some("close".to_string());
    (args, said(note))
}

/// The box a status verb is read for: which forms its `close` reads after the entry.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Collection,
    Scratch,
}

/// Whether the words `after` the entry of a status verb are a form `close` reads in one way. Every
/// `--json` is set aside first: it is the call's flag, which `close` takes out before it reads its
/// words. Then: nothing, `--text <field> <source>`, or `--text` with one argument, which `close`
/// reads as its reason (`-` for stdin, or the text itself); the reader's own refusals of a bad
/// field, source or lone argument still apply; on a collection also one JSON object; on a scratch box also any
/// `--session <id>` (or `--session=<id>`), which the scratch box takes out wherever it stands.
/// Anything else fits more than one reading: `close` reads words left over as its reason
/// (`fixed alpha --json lexer bug`), takes `--encoded` and `--hidden` with no value, and the
/// scratch `close` drops every word after the status, flags it does not know included.
fn one_form(after: &[String], of: Target) -> bool {
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < after.len() {
        let word = after[i].as_str();
        let session_value = after.get(i + 1).is_some_and(|v| !v.starts_with('-'));
        match word {
            "--json" => i += 1,
            "--session" if of == Target::Scratch && session_value => i += 2,
            _ if of == Target::Scratch && word.starts_with("--session=") => i += 1,
            _ => {
                rest.push(word);
                i += 1;
            }
        }
    }
    match rest.as_slice() {
        [] | ["--text", _] | ["--text", _, _] => true,
        [object] => of == Target::Collection && is_json_arg(object),
        _ => false,
    }
}

/// Rule 2: a read word with its entry is `show`.
fn show(mut args: BoxArgs, verb: &str) -> (BoxArgs, Option<Reading>) {
    if entry_at(&args.args).is_none() {
        return (args, None);
    }
    args.verb = Some("show".to_string());
    (args, said(format!("read `{verb}` as `show`")))
}

/// Rule 3: a readme word alone is the view `view` (no verb: the key-only call), which the note
/// names as `shown`. Its `--json` becomes the call's flag, where the parser puts a `--json` typed
/// right after the key.
fn view(
    mut args: BoxArgs,
    verb: &str,
    view: Option<&str>,
    shown: &str,
) -> (BoxArgs, Option<Reading>) {
    if args.args.iter().any(|a| a != "--json") {
        return (args, None);
    }
    args.json |= !args.args.is_empty();
    args.args.clear();
    args.verb = view.map(str::to_string);
    (args, said(format!("read `{verb}` as `{shown}`")))
}

/// The reading of a verb-slot rewrite: its note, and no usage.
fn said(note: String) -> Option<Reading> {
    Some(Reading { note, usage: None })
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

        // The forms after the entry with one reading, every `--json` aside: nothing, one JSON
        // object, `--text <field> <source>`, `--text` with one argument. `close` still refuses a
        // lone field name (`--text reason`) itself.
        for rest in [
            &["x", r#"{"reason":"why"}"#][..],
            &["x", "--json", r#"{"reason":"why"}"#],
            &["x", "--json"],
            &["x", "--text", "reason", "-", "--json"],
            &["x", "--json", "--text", "body", "-"],
            &["x", "--text", "-"],
            &["x", "--text", "the why", "--json"],
            &["x", "--text", "reason"],
        ] {
            let (out, _) = apply(call("l/l", "fixed", rest), r.path());
            assert_eq!(out.verb.as_deref(), Some("close"), "{rest:?}");
            let mut want: Vec<&str> = rest.to_vec();
            want.insert(1, "fixed");
            assert_eq!(out.args, want, "{rest:?}");
        }

        // No entry where the entry belongs: a flag, a JSON object, nothing. Or more after the
        // entry than one of those forms: `fixed the lexer bug` reads as the entry `the` or as a
        // title, and `close` drops a `--json` and takes the words left as its reason, so each is
        // left as it came.
        for rest in [
            &["--text", "reason", "-", "x"][..],
            &[r#"{"reason":"why"}"#, "x"],
            &["--json"],
            &[],
            &["the", "lexer", "bug"],
            &["x", "-"],
            &["--json", "x", "more"],
            &["x", "--json", "lexer", "bug"],
            &["x", "--encoded"],
            &["x", "--hidden"],
            &["x", "--reason", "the", "parser"],
            &["x", "--text", "reason", "-", "extra"],
            &["x", "--text"],
            &["x", r#"{"reason":"why"}"#, "more"],
            &["x", r#"{"reason":"why"}"#, "--text", "reason", "-"],
            &["x", "--text", "reason", "-", "--text", "reason", "-"],
        ] {
            left_alone(r.path(), call("l/l", "fixed", rest));
            left_alone(r.path(), call("l/l", "done", rest));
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

    // mutation: `apply` reads a word typed after `scratch` against a collection of the checkout,
    // or leaves the scratch rules to `run_in`, after the usage row is built.
    #[test]
    fn a_scratch_call_takes_the_scratch_rules_and_no_collections() {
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
        let r = r.path();
        for (verb, rest, want_verb, want_args, said) in [
            (
                "done",
                &["x"][..],
                Some("close"),
                &["x", "done"][..],
                "read `done` as `close x done`",
            ),
            (
                "dropped",
                &["x", "--text", "reason", "-"],
                Some("close"),
                &["x", "dropped", "--text", "reason", "-"],
                "read `dropped` as `close x dropped`",
            ),
            (
                "view",
                &["x"],
                Some("show"),
                &["x"],
                "read `view` as `show`",
            ),
            (
                "readme",
                &[],
                Some("list"),
                &[],
                "read `readme` as `codescout box scratch`",
            ),
            (
                "--readme",
                &[],
                Some("list"),
                &[],
                "read `--readme` as `codescout box scratch`",
            ),
        ] {
            let (out, reading) = apply(call("scratch", verb, rest), r);
            assert_eq!(out.verb.as_deref(), want_verb, "{verb}");
            assert_eq!(out.args, want_args, "{verb}");
            assert_eq!(out.key.as_deref(), Some("scratch"));
            assert_eq!(note(reading).as_deref(), Some(said));
        }
        let (out, _) = apply(call("scratch", "readme", &["--json"]), r);
        assert!(out.json && out.args.is_empty(), "{out:?}");
        // After the entry of `done`: `--json`, `--text <field> <source>`, and `--session <id>`,
        // which the scratch box takes out wherever it stands.
        for rest in [
            &["x", "--json"][..],
            &["x", "--text", "reason", "-", "--json"],
            &["x", "--session", "s-1"],
            &["x", "--session=s-1", "--text", "reason", "-"],
        ] {
            let (out, _) = apply(call("scratch", "done", rest), r);
            assert_eq!(out.verb.as_deref(), Some("close"), "{rest:?}");
            let mut want: Vec<&str> = rest.to_vec();
            want.insert(1, "done");
            assert_eq!(out.args, want, "{rest:?}");
        }
        // A collection's status, an alias of it, an entry key: none is a word of a scratch box
        // here (an entry key of the session's box is read where the session is known). After the
        // entry of `done`, anything but the forms above: scratch `close` takes no JSON object, and
        // drops every word after the status, flags it does not know included.
        for (verb, rest) in [
            ("fixed", &["x"][..]),
            ("open", &["x"]),
            ("done", &["x", "more"]),
            ("done", &[]),
            ("read", &[]),
            ("readme", &["x"]),
            ("2026-12-01-an-entry", &[]),
            ("done", &["lexer", "--reason", "the", "parser"]),
            ("done", &["x", "--json", "more", "words"]),
            ("done", &["x", "--text", "reason", "-", "extra"]),
            ("done", &["x", r#"{"reason":"why"}"#]),
            ("done", &["x", "--session"]),
            ("dropped", &["x", "--encoded"]),
        ] {
            left_alone(r, call("scratch", verb, rest));
        }
    }
}
