//! What only the root box has: its own ledger, the words reserved at the key position, and the
//! key-less form of a call.
//!
//! The root box owns the singleton ledger [`ROOT_LEDGER`]. `codescout box <verb> [args…]`, where
//! `<verb>` is a core verb, acts on that ledger: [`root_form`] moves such a call one place, so the
//! rest of the dispatch reads it as `codescout box runtime <verb> [args…]` and only the usage row
//! tells the two apart. A root script `.codescout/box/scripts/<verb>.py` in the key position is no core
//! verb: it runs as a root verb, with no ledger (`as_root_verb` in the parent module).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use chrono::NaiveDate;
use serde_json::Value;

use super::check::{self, Addendum};
use super::core;
use super::names::{self, BOX_DIR, SCRIPTS_DIR, STATE_DIR};
use super::new::RESERVED_KEYS;
use super::templates::TEMPLATES_DIR;
use super::topics::{normal, topics_in};
use super::{BoxArgs, Outcome};
use crate::librarian::lifecycle::collection::{
    is_live_collection, load_collection_lenient, LoadedCollection,
};
use crate::librarian::lifecycle::schema::StatusClass;
use crate::librarian::lifecycle::table;

pub use super::new::ROOT_LEDGER;

/// The field of a `decision` entry that rejects a candidate topic.
const FIELD_NOT_A_BOX: &str = "not_a_box";
/// The entry kind that records a rejection.
const KIND_DECISION: &str = "decision";
/// How many open entries make a topic a candidate when the readme sets no `candidate_min`.
// cap-class: NOT_A_CAP — the threshold of a classification, not a limit on any result
const DEFAULT_CANDIDATE_MIN: usize = 5;

/// Whether `word` is no box key: a word of [`RESERVED_KEYS`] or the name of a core verb. It reads
/// [`core::CORE`], so a core verb added there is reserved here with no second edit.
pub fn is_reserved_key(word: &str) -> bool {
    RESERVED_KEYS.contains(&word) || core::is_core(word)
}

/// `args` moved one place when its key is a core verb other than `help` (which stays `codescout box
/// help`). A root script stem is never moved here: it runs as a root verb, with no ledger.
/// The moved call has `key` [`ROOT_LEDGER`], `verb` the word, `args` the old verb (when there was
/// one) and the old arguments, and `root_form` set. Any other call comes back unchanged, so a call
/// that names a box keeps its meaning; a reserved key (`help`, `new`, `scratch`) never moves.
///
/// Flags of `box` itself (`--project`, `--json`, `--help`) go before the verb. The verb sits in the
/// key slot, so its first argument fills the verb slot, and clap hands a flag that directly follows
/// that first argument to `box`: a one-argument call with a late `--project` is honoured. A flag
/// after a second argument stays among the verb's arguments.
pub fn root_form(args: BoxArgs) -> BoxArgs {
    let Some(word) = args.key.as_deref() else {
        return args;
    };
    if RESERVED_KEYS.contains(&word) || !core::is_core(word) {
        return args;
    }
    let BoxArgs {
        key,
        verb,
        args: rest,
        project,
        json,
        help,
        root_form: _,
    } = args;
    BoxArgs {
        key: Some(ROOT_LEDGER.to_string()),
        verb: key,
        args: verb.into_iter().chain(rest).collect(),
        project,
        json,
        help,
        root_form: true,
    }
}

/// The refusal of a moved call ([`root_form`]), or `None` when it may run. A core verb that is also
/// the key of a live box is refused whatever the call asks: the reserved name wins, as `help` does,
/// but the line says so instead of acting on the root ledger. Otherwise a call that is not a help
/// request (`asks_for_help`) is refused when the root ledger is not a live collection, except
/// `find`: the key-less `find` searches every live box and never reads the ledger (its `--meaning`
/// form refuses with its own line). A call that was not moved is never refused here.
pub fn refusal(args: &BoxArgs, root: &Path, asks_for_help: bool) -> Option<String> {
    if !args.root_form {
        return None;
    }
    if let Some(word) = args
        .verb
        .as_deref()
        .filter(|w| core::is_core(w) && is_live_collection(root, w))
    {
        return Some(format!(
            "{word:?} is a core verb and also the key of a box; rename the box (a core verb name is \
             reserved), or use codescout box {ROOT_LEDGER} {word}"
        ));
    }
    let needs_ledger = !asks_for_help && args.verb.as_deref() != Some("find");
    (needs_ledger && !is_live_collection(root, ROOT_LEDGER)).then(|| {
        format!(
            "this repository has no root ledger; make it with: codescout box new {ROOT_LEDGER} --title Runtime"
        )
    })
}

/// A topic that enough open entries of the root ledger hold to be worth a box of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub topic: String,
    /// How many open entries count toward the topic.
    pub open: usize,
    /// Their keys, sorted.
    pub entries: Vec<String>,
}

/// The box candidates of the ledger `loaded`: each topic that at least `candidate_min` of its
/// schema (5 when it sets none) open-class entries hold, most entries first and then by topic.
/// A live `decision` entry with `not_a_box: <topic>` rejects the topic: only the open entries
/// created after the newest such decision count toward it. Terminal, blocked, deferred and archived
/// entries never count.
pub fn candidates(loaded: &LoadedCollection) -> Vec<Candidate> {
    let rows = table::rows(&loaded.tree, &loaded.key, false).unwrap_or_default();
    let min = loaded
        .schema()
        .candidate_min
        .map_or(DEFAULT_CANDIDATE_MIN, |n| {
            usize::try_from(n).unwrap_or(usize::MAX)
        });
    let mut rejected_on: BTreeMap<String, NaiveDate> = BTreeMap::new();
    for row in rows.iter().filter(|r| r.entry_kind == KIND_DECISION) {
        let topic = row
            .fields
            .get(FIELD_NOT_A_BOX)
            .and_then(Value::as_str)
            .map(normal)
            .filter(|t| !t.is_empty());
        if let Some(topic) = topic {
            let newest = rejected_on.entry(topic).or_insert(row.created);
            *newest = (*newest).max(row.created);
        }
    }
    let mut held: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in rows.iter().filter(|r| r.class == Some(StatusClass::Open)) {
        for topic in topics_in(&row.fields).unwrap_or_default() {
            if rejected_on.get(&topic).is_some_and(|on| row.created <= *on) {
                continue;
            }
            held.entry(topic).or_default().insert(row.key.to_string());
        }
    }
    let mut out: Vec<Candidate> = held
        .into_iter()
        .filter(|(_, keys)| keys.len() >= min)
        .map(|(topic, keys)| Candidate {
            topic,
            open: keys.len(),
            entries: keys.into_iter().collect(),
        })
        .collect();
    out.sort_by(|a, b| b.open.cmp(&a.open).then_with(|| a.topic.cmp(&b.topic)));
    out
}

/// The open-class entries of the ledger `loaded` that have no topic, by key.
fn without_topic(loaded: &LoadedCollection) -> Vec<String> {
    let rows = table::rows(&loaded.tree, &loaded.key, false).unwrap_or_default();
    let mut keys: Vec<String> = rows
        .iter()
        .filter(|r| r.class == Some(StatusClass::Open) && topics_in(&r.fields).is_none())
        .map(|r| r.key.to_string())
        .collect();
    keys.sort();
    keys
}

/// The old state folder of the box system. Its records of batched writes sit in `batched/`.
const OLD_STATE_DIR: &str = ".codescout/state";

/// The folders the box system kept directly under `.codescout/` before it had [`BOX_DIR`], each with
/// the folder that replaces it and whether git tracks it (`state` is never tracked). These are the
/// old names, not box paths: nothing reads them but the finding of [`legacy_folder_problems`].
const OLD_FOLDERS: [(&str, &str, bool); 3] = [
    (".codescout/scripts", SCRIPTS_DIR, true),
    (".codescout/templates", TEMPLATES_DIR, true),
    (OLD_STATE_DIR, STATE_DIR, false),
];

/// One sentence per old folder of the box system that exists, with the command that moves it. A
/// folder whose new place exists too is to be merged by hand: `git mv` onto it would nest the old
/// folder in the new one. A state folder with a batched record adds the order to flush after the move
/// (or the merge): this binary flushes only the records of the new folder.
fn legacy_folder_problems(root: &Path) -> Vec<String> {
    let is_dir = |rel: &str| std::fs::metadata(root.join(rel)).is_ok_and(|m| m.is_dir());
    let pending =
        std::fs::read_dir(root.join(OLD_STATE_DIR).join("batched")).is_ok_and(|mut it| {
            it.any(|e| e.is_ok_and(|e| e.path().extension().is_some_and(|x| x == "jsonl")))
        });
    OLD_FOLDERS
        .iter()
        .filter(|(old, _, _)| is_dir(old))
        .map(|&(old, new, tracked)| {
            let (mut sentence, then) = if is_dir(new) {
                (
                    format!("{old} and {new} both exist; merge them by hand"),
                    "after merging them",
                )
            } else {
                let mv = if tracked { "git mv" } else { "mv" };
                (
                    format!(
                        "{old} is the old place of {new}; move it: mkdir -p {BOX_DIR} && {mv} {old} {new}"
                    ),
                    "after the move",
                )
            };
            if old == OLD_STATE_DIR && pending {
                sentence.push_str(&format!(
                    "; it holds pending records: run codescout box flush {then}"
                ));
            }
            sentence
        })
        .collect()
}

/// What is wrong with the root box beyond its ledger, one sentence each: an old folder of the box
/// system, a folder of scripts under the name of the root ledger, a root script that a live box
/// shadows, and a live box that a reserved word names.
fn root_problems(root: &Path) -> Vec<String> {
    let mut out = legacy_folder_problems(root);
    let folder = root.join(SCRIPTS_DIR).join(ROOT_LEDGER);
    if std::fs::metadata(&folder).is_ok_and(|m| m.is_dir()) {
        out.push(format!(
            "{SCRIPTS_DIR}/{ROOT_LEDGER}/ is a folder of scripts that never run: the scripts of the root box are the files in {SCRIPTS_DIR}/; move them there and remove the folder"
        ));
    }
    // `verbs(root, None)` keeps a root script that a live box names; `verbs(root, Some(ROOT_LEDGER))`
    // leaves it out (`names::a_box_has_the_name`). The report needs those scripts, so it asks for the
    // root box's verbs (`None`), not the ledger's.
    for verb in names::verbs(root, None) {
        if is_live_collection(root, &verb.name) {
            out.push(format!(
                "{SCRIPTS_DIR}/{name}.py never runs: the box {name} has its name; rename the script or the box",
                name = verb.name
            ));
        }
    }
    let live: BTreeSet<String> = names::live_keys(root)
        .into_iter()
        .filter(|key| is_live_collection(root, key))
        .collect();
    for key in live.iter().filter(|k| is_reserved_key(k)) {
        out.push(format!(
            "the box {key} is unreachable: {key} is a reserved word or a core verb; rename the box"
        ));
    }
    out
}

/// The candidates as the lines of a report; empty when there are none.
fn render_candidates(found: &[Candidate]) -> String {
    if found.is_empty() {
        return String::new();
    }
    let mut text = format!("box candidates ({}):\n", found.len());
    for c in found {
        text.push_str(&format!(
            "- {}: {} open entries ({})\n",
            c.topic,
            c.open,
            c.entries.join(", ")
        ));
    }
    text.push_str(
        "to grow a box: make it with codescout box new <template> <key> --title <title>, and add the line **Grown from:** [[runtime]] to its readme\n\
         to move an entry into it: codescout box promote <entry> --to <key>\n\
         to reject a candidate: file a `decision` entry with `not_a_box: <topic>` and a `topics` value\n",
    );
    text
}

/// `codescout box check`: the findings of the ledger `runtime`, then the root findings (open entries
/// with no topic, then four root problems: an old folder of the box system, a folder
/// `.codescout/box/scripts/runtime/`, a root script a live box shadows, a live box a reserved word
/// names), then the box candidates, then a root `check.py` if
/// there is one. Exit `1` when any finding exists; candidates alone keep the exit `0`. The scope line
/// names what the check read: the ledger folder, the root scripts and the keys of the live
/// collections. With `json`: `{"shown", "scope", "findings": <the ledger's object>, "box_check",
/// "no_topic", "root_problems", "candidates": [{topic, open, entries}]}`.
///
/// An error is a `NOT SHOWN` reason, as in [`check::check_box`]: the ledger cannot be loaded.
pub fn check_root(
    exe: Result<&Path, &str>,
    root: &Path,
    json: bool,
    args: &[String],
    out: &mut dyn Write,
) -> anyhow::Result<Outcome> {
    let loaded = load_collection_lenient(root, ROOT_LEDGER)?;
    let no_topic = without_topic(&loaded);
    let problems = root_problems(root);
    let found = candidates(&loaded);
    let live = names::live_keys(root)
        .into_iter()
        .filter(|key| is_live_collection(root, key))
        .count();
    let extra = Addendum {
        scope: format!(
            "check: {ROOT_LEDGER} ({dir}) and the root box. Scope: the ledger folder {dir}, the scripts in {SCRIPTS_DIR}/, the old folders of the box system and the keys of {live} live {collections}; a cited target in another folder is not checked.",
            dir = loaded.dir,
            collections = if live == 1 { "collection" } else { "collections" }
        ),
        lists: vec![
            ("entries with no topic", no_topic.clone()),
            ("root problems", problems.clone()),
        ],
        notes: render_candidates(&found),
        json: [
            ("no_topic".to_string(), serde_json::json!(no_topic)),
            ("root_problems".to_string(), serde_json::json!(problems)),
            (
                "candidates".to_string(),
                found
                    .iter()
                    .map(|c| serde_json::json!({"topic": c.topic, "open": c.open, "entries": c.entries}))
                    .collect(),
            ),
        ]
        .into_iter()
        .collect(),
    };
    check::check_with(exe, root, ROOT_LEDGER, json, args, out, Some(&extra))
}

#[cfg(test)]
mod tests {
    use super::super::topics::topics_of;
    use super::*;

    fn call(key: &str, verb: Option<&str>, rest: &[&str]) -> BoxArgs {
        BoxArgs {
            key: Some(key.to_string()),
            verb: verb.map(str::to_string),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        }
    }

    /// A repository directory holding each of `files` (relative paths; the folders are made).
    fn repo_with(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x\n").unwrap();
        }
        dir
    }

    #[test]
    fn a_repository_with_no_old_folder_has_no_move_finding() {
        let repo = repo_with(&[
            ".codescout/box/scripts/frictions/find.py",
            ".codescout/box/templates/adr/readme.md",
            ".codescout/box/state/frictions/x",
        ]);
        assert_eq!(root_problems(repo.path()), Vec::<String>::new());
    }

    #[test]
    fn an_old_folder_is_one_finding_with_the_command_that_moves_it() {
        for (old, new, mv) in [
            (
                ".codescout/scripts",
                ".codescout/box/scripts",
                "git mv .codescout/scripts .codescout/box/scripts",
            ),
            (
                ".codescout/templates",
                ".codescout/box/templates",
                "git mv .codescout/templates .codescout/box/templates",
            ),
            (
                ".codescout/state",
                ".codescout/box/state",
                "mv .codescout/state .codescout/box/state",
            ),
        ] {
            let repo = repo_with(&[&format!("{old}/a")]);
            assert_eq!(
                root_problems(repo.path()),
                [format!(
                    "{old} is the old place of {new}; move it: mkdir -p .codescout/box && {mv}"
                )],
                "{old}"
            );
        }
    }

    #[test]
    fn the_three_old_folders_are_three_findings() {
        let repo = repo_with(&[
            ".codescout/scripts/a",
            ".codescout/templates/a",
            ".codescout/state/a",
        ]);
        assert_eq!(root_problems(repo.path()).len(), 3);
    }

    #[test]
    fn an_old_state_folder_with_a_pending_record_says_to_flush() {
        let repo = repo_with(&[".codescout/state/batched/s1.jsonl"]);
        assert_eq!(
            root_problems(repo.path()),
            [
                ".codescout/state is the old place of .codescout/box/state; move it: mkdir -p .codescout/box && mv .codescout/state .codescout/box/state; it holds pending records: run codescout box flush after the move"
            ]
        );
        // A `batched` folder with only the `.last` marker of a session holds no record.
        let repo = repo_with(&[".codescout/state/batched/s1.last"]);
        assert!(
            !root_problems(repo.path())[0].contains("pending"),
            "{:?}",
            root_problems(repo.path())
        );
        // Only the state folder is read for records.
        let repo = repo_with(&[".codescout/scripts/batched/s1.jsonl"]);
        assert!(!root_problems(repo.path())[0].contains("pending"));
    }

    /// This binary flushes only the records of the new folder, so the order is: move, then flush.
    #[test]
    fn the_flush_comes_after_the_move_of_the_state_folder() {
        let repo = repo_with(&[".codescout/state/batched/s1.jsonl"]);
        let problems = root_problems(repo.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].ends_with("run codescout box flush after the move"),
            "{problems:?}"
        );
        assert!(!problems[0].contains("first"), "{problems:?}");
        let repo = repo_with(&[
            ".codescout/state/batched/s1.jsonl",
            ".codescout/box/state/x",
        ]);
        let problems = root_problems(repo.path());
        assert!(
            problems[0].ends_with("run codescout box flush after merging them"),
            "{problems:?}"
        );
        assert!(!problems[0].contains("first"), "{problems:?}");
    }

    #[test]
    fn both_folders_at_once_say_to_merge_them_by_hand() {
        let repo = repo_with(&[
            ".codescout/scripts/old.py",
            ".codescout/box/scripts/new.py",
            ".codescout/state/batched/s1.jsonl",
            ".codescout/box/state/batched/s2.jsonl",
        ]);
        let problems = root_problems(repo.path());
        assert_eq!(
            problems,
            [
                ".codescout/scripts and .codescout/box/scripts both exist; merge them by hand",
                ".codescout/state and .codescout/box/state both exist; merge them by hand; it holds pending records: run codescout box flush after merging them",
            ]
        );
        assert!(
            problems.iter().all(|p| !p.contains("git mv")),
            "{problems:?}"
        );
    }

    #[test]
    fn root_form_moves_the_call_one_place() {
        assert_eq!(
            root_form(call("add", Some("--title"), &["T"])),
            BoxArgs {
                root_form: true,
                ..call(ROOT_LEDGER, Some("add"), &["--title", "T"])
            }
        );
        // A core verb with no argument: nothing moves into the arguments.
        assert_eq!(
            root_form(call("list", None, &[])),
            BoxArgs {
                root_form: true,
                ..call(ROOT_LEDGER, Some("list"), &[])
            }
        );
        for unchanged in [
            call("frictions", Some("list"), &[]),
            call("new", Some("worklog"), &["s", "--title", "T"]),
            call("help", Some("show"), &[]),
            call("scratch", None, &[]),
            call(ROOT_LEDGER, Some("add"), &["--title", "T"]),
        ] {
            assert_eq!(root_form(unchanged.clone()), unchanged);
        }
    }
    // mutation: let `root_form` move a word that is not a core verb; the script stem then moves.
    #[test]
    fn root_form_never_moves_a_root_script_stem() {
        // A root script runs as a root verb (`as_root_verb`), so its stem stays in the key slot here,
        // whether or not the file exists: `root_form` reads only the word.
        for unchanged in [
            call("hello", Some("x"), &["y"]),
            call("measure", None, &[]),
            call("frictions", None, &[]),
        ] {
            assert_eq!(root_form(unchanged.clone()), unchanged);
        }
    }

    #[test]
    fn every_core_verb_and_every_reserved_key_is_reserved() {
        for verb in core::CORE {
            assert!(is_reserved_key(verb.name), "{}", verb.name);
        }
        for key in RESERVED_KEYS {
            assert!(is_reserved_key(key), "{key}");
        }
        assert!(!is_reserved_key(ROOT_LEDGER));
        assert!(!is_reserved_key("frictions"));
    }

    // The tests of the box candidates: a ledger loaded from a temporary repository.

    use crate::librarian::lifecycle::collection::load_collection_dir;

    const LEDGER_DIR: &str = "docs/trackers/ledgers/runtime";

    /// A ledger readme with kinds `note` and `decision`, the fields `topics` and `not_a_box`, and
    /// the statuses `open` and `done`; `extra` is more frontmatter lines (`candidate_min`).
    fn ledger_readme(extra: &str) -> String {
        format!("---\ntitle: R\nentry_kinds: [note, decision]\nfields:\n  topics:\n    type: list\n  not_a_box:\n    type: scalar\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n{extra}---\n")
    }

    /// An entry file: `extra` is more frontmatter lines.
    fn ledger_entry(kind: &str, status: &str, created: &str, extra: &str) -> String {
        format!("---\nentry_kind: {kind}\ntitle: t\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{extra}---\n")
    }

    /// `n` open notes `<prefix>-1` … `<prefix>-n` created on `created` with `topics: [<topics>]`.
    fn notes(prefix: &str, n: usize, created: &str, topics: &str) -> Vec<(String, String)> {
        (1..=n)
            .map(|i| {
                (
                    format!("{prefix}-{i}"),
                    ledger_entry("note", "open", created, &format!("topics: [{topics}]\n")),
                )
            })
            .collect()
    }

    fn ledger(readme_extra: &str, entries: &[(String, String)]) -> LoadedCollection {
        let t = tempfile::tempdir().unwrap();
        let write = |rel: String, text: &str| {
            let path = t.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            format!("{LEDGER_DIR}/readme.md"),
            &ledger_readme(readme_extra),
        );
        for (stem, text) in entries {
            write(format!("{LEDGER_DIR}/{stem}.md"), text);
        }
        load_collection_dir(t.path(), LEDGER_DIR).unwrap()
    }

    #[test]
    fn a_topic_with_five_open_entries_is_a_candidate() {
        let mut entries = notes("g", 5, "2026-11-01", "gate");
        entries.extend(notes("d", 4, "2026-11-01", "docs"));
        let got = candidates(&ledger("", &entries));
        assert_eq!(
            got,
            [Candidate {
                topic: "gate".to_string(),
                open: 5,
                entries: ["g-1", "g-2", "g-3", "g-4", "g-5"]
                    .map(String::from)
                    .to_vec(),
            }]
        );
    }

    #[test]
    fn topics_are_trimmed_and_lowercased() {
        let mut entries = notes("a", 3, "2026-11-01", "\"Gate \"");
        entries.extend(notes("b", 2, "2026-11-01", "gate"));
        let got = candidates(&ledger("", &entries));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!((got[0].topic.as_str(), got[0].open), ("gate", 5));
        // Not a list, or an empty list: no topics.
        let l = ledger(
            "",
            &[
                (
                    "s".to_string(),
                    ledger_entry("note", "open", "2026-11-01", "topics: gate\n"),
                ),
                (
                    "e".to_string(),
                    ledger_entry("note", "open", "2026-11-01", "topics: []\n"),
                ),
                (
                    "m".to_string(),
                    ledger_entry("note", "open", "2026-11-01", "topics: [\" \", 3]\n"),
                ),
                (
                    "n".to_string(),
                    ledger_entry("note", "open", "2026-11-01", ""),
                ),
                (
                    "ok".to_string(),
                    ledger_entry("note", "open", "2026-11-01", "topics: [\" Gate\", \"\"]\n"),
                ),
            ],
        );
        let topics: BTreeMap<String, Option<Vec<String>>> = l
            .node()
            .entries
            .iter()
            .map(|e| (e.key.to_string(), topics_of(&e.meta)))
            .collect();
        assert_eq!(topics["s"], None);
        assert_eq!(topics["e"], None);
        assert_eq!(topics["m"], None);
        assert_eq!(topics["n"], None);
        assert_eq!(topics["ok"], Some(vec!["gate".to_string()]));
    }

    #[test]
    fn a_not_a_box_decision_hides_its_topic_until_new_entries_come() {
        let mut entries = notes("old", 6, "2026-11-01", "gate");
        entries.push((
            "no-gate".to_string(),
            // The value compares trimmed and lowercased, like a topic.
            ledger_entry("decision", "done", "2026-11-10", "not_a_box: \" Gate\"\n"),
        ));
        assert_eq!(candidates(&ledger("", &entries)), []);
        entries.extend(notes("new", 5, "2026-11-12", "gate"));
        let got = candidates(&ledger("", &entries));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!((got[0].topic.as_str(), got[0].open), ("gate", 5));
        assert_eq!(got[0].entries.len(), 5);
        assert!(got[0].entries.iter().all(|k| k.starts_with("new-")));
        // Another topic is not hidden by it.
        entries.extend(notes("x", 5, "2026-11-01", "docs"));
        let topics: Vec<String> = candidates(&ledger("", &entries))
            .into_iter()
            .map(|c| c.topic)
            .collect();
        assert_eq!(topics, ["docs", "gate"]);
    }
    /// Only entries created strictly after the decision count again: one created on its date does not.
    #[test]
    fn an_entry_created_on_the_decision_date_does_not_count() {
        let mut entries = vec![(
            "no-gate".to_string(),
            ledger_entry("decision", "done", "2026-11-10", "not_a_box: gate\n"),
        )];
        entries.extend(notes("same-day", 5, "2026-11-10", "gate"));
        assert_eq!(candidates(&ledger("", &entries)), []);
        entries.extend(notes("next-day", 5, "2026-11-11", "gate"));
        let got = candidates(&ledger("", &entries));
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(
            got[0].entries.iter().all(|k| k.starts_with("next-day-")),
            "{got:?}"
        );
    }

    #[test]
    fn the_newest_not_a_box_decision_counts() {
        let mut entries = notes("a", 5, "2026-11-01", "gate");
        entries.extend(notes("b", 5, "2026-11-12", "gate"));
        for (stem, day) in [("d1", "2026-11-10"), ("d2", "2026-11-15")] {
            entries.push((
                stem.to_string(),
                ledger_entry("decision", "done", day, "not_a_box: gate\n"),
            ));
        }
        assert_eq!(candidates(&ledger("", &entries)), []);
    }

    #[test]
    fn terminal_and_archived_entries_do_not_count() {
        let mut entries = notes("g", 4, "2026-11-01", "gate");
        entries.push((
            "z".to_string(),
            ledger_entry("note", "done", "2026-11-01", "topics: [gate]\n"),
        ));
        assert_eq!(candidates(&ledger("", &entries)), []);
        let mut entries = notes("g", 4, "2026-11-01", "gate");
        entries.push((
            "archive/2026-10-01-b".to_string(),
            ledger_entry("note", "open", "2026-10-01", "topics: [gate]\n"),
        ));
        let l = ledger("", &entries);
        let all = crate::librarian::lifecycle::table::rows(&l.tree, &l.key, true).unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(all.iter().filter(|r| r.archived).count(), 1);
        assert_eq!(candidates(&l), []);
    }

    #[test]
    fn candidate_min_from_the_readme_is_used() {
        let entries = notes("g", 2, "2026-11-01", "gate");
        let got = candidates(&ledger("candidate_min: 2\n", &entries));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].open, 2);
        assert_eq!(candidates(&ledger("", &entries)), []);
    }

    #[test]
    fn candidates_sort_by_open_count_then_topic() {
        let mut entries = notes("a", 5, "2026-11-01", "beta");
        entries.extend(notes("b", 6, "2026-11-01", "alpha"));
        entries.extend(notes("c", 5, "2026-11-01", "alpha2, \"alpha\""));
        let got: Vec<(String, usize)> = candidates(&ledger("", &entries))
            .into_iter()
            .map(|c| (c.topic, c.open))
            .collect();
        assert_eq!(
            got,
            [
                ("alpha".to_string(), 11),
                ("alpha2".to_string(), 5),
                ("beta".to_string(), 5)
            ]
        );
    }

    #[test]
    fn the_candidates_hint_names_the_steps_that_exist() {
        let found = [Candidate {
            topic: "gate".to_string(),
            open: 5,
            entries: ["g-1", "g-2"].map(String::from).to_vec(),
        }];
        let text = render_candidates(&found);
        assert!(
            text.starts_with("box candidates (1):\n- gate: 5 open entries (g-1, g-2)\n"),
            "{text}"
        );
        assert!(
            text.contains("codescout box new <template> <key> --title <title>"),
            "{text}"
        );
        assert!(text.contains("**Grown from:** [[runtime]]"), "{text}");
        assert!(
            text.contains("`decision` entry with `not_a_box: <topic>` and a `topics` value"),
            "{text}"
        );
        assert!(
            text.contains("codescout box promote <entry> --to <key>"),
            "{text}"
        );
        assert!(render_candidates(&[]).is_empty());
    }
}
