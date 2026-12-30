//! What only the root box has: its own ledger, the words reserved at the key position, and the
//! key-less form of a call.
//!
//! The root box owns the singleton ledger [`ROOT_LEDGER`]. `codescout box <verb> [args…]`, where
//! `<verb>` is a core verb, acts on that ledger: [`root_form`] moves such a call one place, so the
//! rest of the dispatch reads it as `codescout box runtime/runtime <verb> [args…]` and only the usage row
//! tells the two apart. A root script `docs/boxes/scripts/<verb>.py` in the key position is no core
//! verb: it runs as a root verb, with no ledger (`as_root_verb` in the parent module).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use chrono::NaiveDate;
use serde_json::Value;

use super::check::{self, Addendum};
use super::core;
use super::layout::layout_notes;
use super::names::{self, BOX_DIR, OLD_SCRIPTS_DIR, SCRIPTS_DIR, STATE_DIR};
use super::new::RESERVED_KEYS;
use super::templates::TEMPLATES_DIR;
use super::topics::{normal, topics_in};
use super::{on_box, BoxArgs, Outcome};
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::{
    is_live_collection, load_collection_lenient, readme_problems, resolve, LoadedCollection,
};
use crate::librarian::lifecycle::layout::SCRIPTS_FOLDER;
use crate::librarian::lifecycle::schema::StatusClass;
use crate::librarian::lifecycle::table;

pub use super::new::ROOT_LEDGER;
use super::new::ROOT_LEDGER_NAME;

/// The field of a `decision` entry that rejects a candidate topic.
const FIELD_NOT_A_BOX: &str = "not_a_box";
/// The entry kind that records a rejection.
const KIND_DECISION: &str = crate::librarian::lifecycle::timeline::load::DECISION_KIND;
/// How many open entries make a topic a candidate when the readme sets no `candidate_min`.
// cap-class: NOT_A_CAP — the threshold of a classification, not a limit on any result
const DEFAULT_CANDIDATE_MIN: usize = 5;

/// Whether `word` is no box key: a word of [`RESERVED_KEYS`] or the name of a core verb. It reads
/// [`core::CORE`], so a core verb added there is reserved here with no second edit.
pub fn is_reserved_key(word: &str) -> bool {
    RESERVED_KEYS.contains(&word) || core::is_core(word)
}

/// Whether `word` names a box or a collection of this repository: a word that is not a flag, and
/// either a live box key or an address that [`collection::resolve`] finds. `list <word>` lists that
/// target instead of the root ledger.
///
/// [`collection::resolve`]: crate::librarian::lifecycle::collection::resolve
pub(super) fn names_a_target(root: &Path, word: &str) -> bool {
    !word.starts_with('-')
        && (super::names::as_box_key(root, word).is_some()
            || crate::librarian::lifecycle::collection::resolve(root, word).is_ok())
}

/// The collection and the entry that `word` names when it is `<collection>/<entry>`: `word` is no
/// target itself, and what stands before its last `/` is one ([`names_a_target`]). Whether the entry
/// exists is for `show` to say, with its own refusal.
fn split_entry_address(root: &Path, word: &str) -> Option<(String, String)> {
    if names_a_target(root, word) {
        return None;
    }
    let (head, tail) = word.rsplit_once('/')?;
    (!tail.is_empty() && names_a_target(root, head)).then(|| (head.to_string(), tail.to_string()))
}

/// The collection a `show` is aimed at, and the arguments `show` gets there, when the call writes
/// the entry after or inside the collection: `show <collection> <entry>` and `show
/// <collection>/<entry>` (a call moved to the root ledger, `root_form`; `args` are its arguments), and
/// `<collection>/<entry> show` (the key slot holds the address). Words whose `/` is in the title of an
/// entry ([`on_box::titled`]) are aimed at the one collection that holds it. `None` for any other call,
/// which keeps its meaning.
pub(super) fn show_aim(
    root: &Path,
    root_form: bool,
    key: &str,
    args: &[String],
) -> Option<(String, Vec<String>)> {
    let with_entry = |entry: String, rest: &[String]| -> Vec<String> {
        std::iter::once(entry).chain(rest.iter().cloned()).collect()
    };
    let (word, rest) = match root_form {
        true => (args.first()?.as_str(), &args[1..]),
        false => (key, args),
    };
    if root_form && names_a_target(root, word) {
        return (!rest.is_empty()).then(|| (word.to_string(), rest.to_vec()));
    }
    let (collection, entry) = split_entry_address(root, word)?;
    match on_box::titled(root, word).as_slice() {
        [one] => Some((one.to_string(), with_entry(word.to_string(), rest))),
        // The `show` without a box key takes the best fit, or names each collection.
        [_, _, ..] if root_form => None,
        _ => Some((collection, with_entry(entry, rest))),
    }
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

/// Why a call that needs the root ledger does not run, without the remedy.
pub(super) const NO_LEDGER: &str = "this repository has no root ledger";

/// [`NO_LEDGER`] with the command that makes the ledger.
pub(super) fn no_root_ledger() -> String {
    format!("{NO_LEDGER}; make it with: codescout box new {ROOT_LEDGER_NAME} --title Runtime")
}

/// The refusal of a moved call ([`root_form`]), or `None` when it may run. A core verb that is also
/// the key of a live box is refused whatever the call asks: the reserved name wins, as `help` does,
/// but the line says so instead of acting on the root ledger. Otherwise a call that is not a help
/// request (`asks_for_help`) is refused when the root ledger is not a live collection (a first `add`
/// has made it by then, or was refused by [`super::skeleton::before_first_add`]), except
/// calls that do not require the root ledger to exist: `find` (its `--meaning` form ranks over
/// every box, `meaning_run`), `list --ready`, filtered `list`, `check --garden`, `list`/`check`
/// naming a target box or collection, and `show`. The refusal of
/// `check` adds one line per old folder of the box system ([`legacy_folder_problems`]), so a
/// repository that has not moved yet still hears of it. A call that was not moved is never refused
/// here.
pub fn refusal(args: &BoxArgs, root: &Path, asks_for_help: bool) -> Option<String> {
    if !args.root_form {
        return None;
    }
    if let Some(word) = args
        .verb
        .as_deref()
        .filter(|w| core::is_core(w) && names::names_a_box(root, w))
    {
        return Some(format!(
            "{word:?} is a core verb and also the key of a box; rename the box (a core verb name is \
             reserved), or use codescout box {ROOT_LEDGER} {word}"
        ));
    }
    // None of these calls requires the root ledger to exist (when live, it is read like any other
    // collection):
    // - `find`, `list --ready`, and `list` with a filter (read as a `find`) sweep every box;
    // - `check --garden` inspects the graph across boxes;
    // - `list <target>` and `check <target>` operate on that box or collection (`names_a_target`);
    // - `show` looks for its entry in every collection, and says itself that there is no ledger
    //   (`read::show_keyless`).
    let needs_no_root_ledger = args.verb.as_deref() == Some("find")
        || (args.verb.as_deref() == Some("list")
            && (super::read::asks_ready(&args.args) || super::read::asks_a_filter(&args.args)))
        || (args.verb.as_deref() == Some("check") && super::check::asks_garden(&args.args))
        || (matches!(args.verb.as_deref(), Some("list" | "check"))
            && args.args.first().is_some_and(|w| names_a_target(root, w)))
        || args.verb.as_deref() == Some("show");
    let needs_ledger = !asks_for_help && !needs_no_root_ledger;
    (needs_ledger && !is_live_collection(root, ROOT_LEDGER)).then(|| {
        let mut reason = no_root_ledger();
        if args.verb.as_deref() == Some("check") {
            for sentence in legacy_folder_problems(root) {
                reason.push('\n');
                reason.push_str(&sentence);
            }
        }
        reason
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
    let rows = table::rows(&loaded.tree, &loaded.address, false).unwrap_or_default();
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
    let rows = table::rows(&loaded.tree, &loaded.address, false).unwrap_or_default();
    let mut keys: Vec<String> = rows
        .iter()
        .filter(|r| r.class == Some(StatusClass::Open) && topics_in(&r.fields).is_none())
        .map(|r| r.key.to_string())
        .collect();
    keys.sort();
    keys
}

/// The topics the open entries of the root ledger of `root` hold, most held first and then by topic
/// ([`open_topics`]); empty when the ledger cannot be loaded.
pub(super) fn root_topics_in_use(root: &Path) -> Vec<(String, usize)> {
    load_collection_lenient(root, ROOT_LEDGER)
        .map(|loaded| open_topics(&loaded))
        .unwrap_or_default()
}

/// The topics of the open entries of the ledger `loaded` with how many hold each, most held first.
fn open_topics(loaded: &LoadedCollection) -> Vec<(String, usize)> {
    let rows = table::rows(&loaded.tree, &loaded.address, false).unwrap_or_default();
    let mut held: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows.iter().filter(|r| r.class == Some(StatusClass::Open)) {
        let own: BTreeSet<String> = topics_in(&row.fields)
            .unwrap_or_default()
            .into_iter()
            .collect();
        for topic in own {
            *held.entry(topic).or_default() += 1;
        }
    }
    let mut topics: Vec<(String, usize)> = held.into_iter().collect();
    topics.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    topics
}

/// The note that `add` prints after it filed an entry in the root ledger with no topic. `check` lists
/// an open entry with no topic as a finding ([`without_topic`]), and nothing told the agent so at the
/// moment it knew the subject. A refusal would break the decision that a box verb does what the agent
/// meant: the entry is filed, and the note says how to give it a topic and which topics are in use
/// (`in_use` from [`root_topics_in_use`]: at most [`NOTE_TOPICS`] of them, then how many more).
pub(super) fn no_topic_note(in_use: &[(String, usize)]) -> String {
    let mut named: Vec<String> = in_use
        .iter()
        .take(NOTE_TOPICS)
        .map(|(topic, n)| format!("{topic} ({n})"))
        .collect();
    if in_use.len() > NOTE_TOPICS {
        named.push(format!("and {} more", in_use.len() - NOTE_TOPICS));
    }
    let in_use = if named.is_empty() {
        "no topic is in use yet".to_string()
    } else {
        format!("in use: {}", named.join(", "))
    };
    format!(
        "filed with no topic, and `codescout box check` lists an open entry with no topic; give it one with \
         `codescout box {ROOT_LEDGER} edit <entry> '{{\"fields\":{{\"topics\":[\"<topic>\"]}}}}'` ({in_use}); \
         `--topics T` on add files it with one"
    )
}

/// The topics `no_topic_note` names before it counts the rest.
const NOTE_TOPICS: usize = 8;

/// The old state folder of the box system. Its records of batched writes sit in `batched/`.
const OLD_STATE_DIR: &str = ".codescout/state";

/// The folders the box system kept directly under `.codescout/` before it had [`BOX_DIR`], each with
/// the folder that replaces it. These are the old names, not box paths: nothing reads them but the
/// finding of [`legacy_folder_problems`], which asks git at run time whether a folder is tracked.
const OLD_FOLDERS: [(&str, &str); 3] = [
    (".codescout/scripts", OLD_SCRIPTS_DIR),
    (".codescout/templates", TEMPLATES_DIR),
    (OLD_STATE_DIR, STATE_DIR),
];

/// One sentence per old folder of the box system that exists, with the command that moves it. A
/// folder whose new place exists too is to be merged by hand: `git mv` onto it would nest the old
/// folder in the new one. A state folder with a batched record adds the order to flush after the move
/// (or the merge): this binary flushes only the records of the new folder. An old path that is a
/// link is removed with `rm`, never `rm -rf` (the link's target is the new folder). An old scripts
/// or templates folder that holds nothing but cache files ([`holds_only_cache`]) is removed whole:
/// a merge or a checkout removes the tracked files and leaves the ignored `__pycache__`.
fn legacy_folder_problems(root: &Path) -> Vec<String> {
    let is_dir = |rel: &str| std::fs::metadata(root.join(rel)).is_ok_and(|m| m.is_dir());
    let pending =
        std::fs::read_dir(root.join(OLD_STATE_DIR).join("batched")).is_ok_and(|mut it| {
            it.any(|e| e.is_ok_and(|e| e.path().extension().is_some_and(|x| x == "jsonl")))
        });
    OLD_FOLDERS
        .iter()
        .filter_map(|&(old, new)| {
            let kind = old_kind(root, old)?;
            if kind == OldKind::Link {
                return Some(format!(
                    "{old} is a link; remove it from the repository root: rm {old}"
                ));
            }
            if old != OLD_STATE_DIR && holds_only_cache(&root.join(old)) {
                return Some(format!(
                    "{old} holds only cache files; remove it from the repository root: rm -rf {old}"
                ));
            }
            let (mut sentence, then) = if is_dir(new) {
                (
                    format!("{old} and {new} both exist; merge them by hand"),
                    "after merging them",
                )
            } else {
                // `git mv` moves only what git tracks: a folder never committed, or empty, takes `mv`.
                let mv = if super::tracked_below(root, old) { "git mv" } else { "mv" };
                (
                    format!(
                        "{old} is the old place of {new}; move it from the repository root: mkdir -p {BOX_DIR} && {mv} {old} {new}"
                    ),
                    "after the move",
                )
            };
            if new == OLD_SCRIPTS_DIR {
                // The verbs are read from the box folders now: `migrate` places them.
                sentence.push_str(&format!("; then run {} migrate", super::box_command()));
            }
            if old == OLD_STATE_DIR && pending {
                sentence.push_str(&format!(
                    "; it holds pending records: run {} flush {then}",
                    super::box_command()
                ));
            }
            Some(sentence)
        })
        .collect()
}

/// How an old folder of the box system sits at its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OldKind {
    /// A symbolic link, whatever it points at.
    Link,
    /// A folder.
    Folder,
}

/// The kind of the old path `old` under `root`, or `None` when no folder and no link is there. The
/// path is not followed: a link is a link.
fn old_kind(root: &Path, old: &str) -> Option<OldKind> {
    let meta = std::fs::symlink_metadata(root.join(old)).ok()?;
    if meta.file_type().is_symlink() {
        Some(OldKind::Link)
    } else if meta.is_dir() {
        Some(OldKind::Folder)
    } else {
        None
    }
}

/// How many entries [`holds_only_cache`] looks at before it gives up.
// cap-class: NOT_A_CAP — a bound on a walk that only classifies a folder; no result is cut
const CACHE_WALK_ENTRIES: usize = 2000;

/// Whether the folder `dir` holds cache files and no other file: every file below it sits under a
/// `__pycache__` folder or ends in `.pyc` or `.pyo`, and there is at least one. It lists names and
/// reads no file. A link or any other file, or a walk past [`CACHE_WALK_ENTRIES`] entries, says no.
fn holds_only_cache(dir: &Path) -> bool {
    fn walk(dir: &Path, in_cache: bool, seen: &mut usize, files: &mut usize) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries {
            *seen += 1;
            if *seen > CACHE_WALK_ENTRIES {
                return false;
            }
            let Ok(entry) = entry else { return false };
            let Ok(file_type) = entry.file_type() else {
                return false;
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let ok = if file_type.is_dir() {
                walk(
                    &entry.path(),
                    in_cache || name == "__pycache__",
                    seen,
                    files,
                )
            } else {
                *files += 1;
                file_type.is_file()
                    && (in_cache || name.ends_with(".pyc") || name.ends_with(".pyo"))
            };
            if !ok {
                return false;
            }
        }
        true
    }
    let mut files = 0;
    walk(dir, false, &mut 0, &mut files) && files > 0
}

/// The old folders that exist, as paths under the repository (a link counts).
pub(super) fn old_folders_present(root: &Path) -> Vec<&'static str> {
    OLD_FOLDERS
        .iter()
        .filter(|&&(old, _)| old_kind(root, old).is_some())
        .map(|&(old, _)| old)
        .collect()
}

/// The clause that ends a refusal about the new folder `new` when its old folder exists: it names
/// the old place and the command that says what to do. Empty when the old folder does not exist.
pub(super) fn old_place_pointer(root: &Path, new: &str) -> String {
    OLD_FOLDERS
        .iter()
        .find(|&&(old, n)| n == new && old_kind(root, old).is_some())
        .map(|&(old, n)| format!("; {old} is the old place of {n}: run codescout box check"))
        .unwrap_or_default()
}

/// What is wrong with the root box beyond its ledger, one sentence each: an old folder of the box
/// system, a folder of scripts of the root ledger's own (its scripts are the root scripts), a root
/// script that a box shadows, a box that a reserved word names, and a collection whose readme gives
/// no schema (so the collection cannot be loaded).
fn root_problems(root: &Path) -> Vec<String> {
    let mut out = legacy_folder_problems(root);
    // The root ledger's verbs are the root scripts, so a `scripts/` folder in its folder never runs.
    if let Ok(ledger) = resolve(root, ROOT_LEDGER) {
        let rel = format!("{}/{SCRIPTS_FOLDER}", ledger.dir());
        if std::fs::metadata(root.join(&rel)).is_ok_and(|m| m.is_dir()) {
            out.push(format!(
                "{rel}/ is a folder of scripts that never run: the scripts of the root box are the files in {SCRIPTS_DIR}/; move them there and remove the folder"
            ));
        }
    }
    // `verbs(root, None)` keeps a root script that a box names; the root ledger's verbs leave it out
    // (`names::a_box_has_the_name`). The report needs those scripts, so it asks for the root box's
    // verbs (`None`), not the ledger's.
    for verb in names::verbs(root, None) {
        if names::names_a_box(root, &verb.name) {
            out.push(format!(
                "{SCRIPTS_DIR}/{name}.py never runs: the box {name} has its name; rename the script or the box",
                name = verb.name
            ));
        }
    }
    // A reserved word in the key position never opens a box: a box key, or the bare name of a
    // collection (its address still reaches it), that is reserved is unreachable that way.
    let mut reserved: BTreeSet<String> = BTreeSet::new();
    for key in names::live_keys(root) {
        let name = key.rsplit('/').next().unwrap_or(&key);
        if is_reserved_key(name) && names::names_a_box(root, name) {
            reserved.insert(name.to_string());
        }
    }
    for key in reserved {
        out.push(format!(
            "the box {key} is unreachable: {key} is a reserved word or a core verb; rename the box"
        ));
    }
    // A collection whose readme gives no schema cannot be loaded, and its own `check` refuses it; the
    // root check, which reads the readme of every live collection, names it too.
    for address in collection_addresses(root) {
        for problem in readme_problems(root, &address) {
            out.push(format!(
                "{}/readme.md cannot be loaded: {problem}",
                address.dir()
            ));
        }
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
    // The root ledger's readme key, `<box>-<collection>`, is what a `[[...]]` citation of it names.
    let grown_from = ROOT_LEDGER.replace('/', "-");
    text.push_str(&format!(
        "to grow a box: make it with {command} new <template> <box>/<collection> --title <title>, and add the line **Grown from:** [[{grown_from}]] to its readme\n\
         to move an entry into it: {command} promote <entry> --to <box>/<collection>\n\
         to reject a candidate: file a `decision` entry with `not_a_box: <topic>` and a `topics` value\n",
        command = super::box_command(),
    ));
    text
}

/// `codescout box check`: the findings of the ledger `runtime`, then the root findings (open entries
/// with no topic, then five root problems: an old folder of the box system, a folder
/// `docs/boxes/runtime/runtime/scripts/`, a root script a box shadows, a box a reserved word
/// names, a collection readme that cannot be loaded), then the box candidates, then a root `check.py` if
/// there is one. Exit `1` when any finding exists; candidates alone keep the exit `0`. The scope line
/// names what the check read: the ledger folder, the root scripts and the keys and readmes of the live
/// collections. After the candidates come the layout notes ([`layout_notes`]) as a `layout notes (N):`
/// list with one `- <note>` line each, nothing when there are none; they never change the exit code. With `json`: `{"shown", "scope", "findings": <the ledger's object>,
/// "box_check", "no_topic", "root_problems", "candidates": [{topic, open, entries}],
/// "layout_notes": [string]}`.
///
/// An error is a `NOT SHOWN` reason, as in [`check::check_box`]: the ledger cannot be loaded.
pub fn check_root(
    exe: Result<&Path, &str>,
    root: &Path,
    json: bool,
    args: &[String],
    out: &mut dyn Write,
) -> anyhow::Result<Outcome> {
    if check::asks_garden(args) {
        return check::garden_root(root, json, args, out);
    }
    let loaded = load_collection_lenient(root, ROOT_LEDGER)?;
    let no_topic = without_topic(&loaded);
    let problems = root_problems(root);
    let found = candidates(&loaded);
    let layout: Vec<String> = layout_notes(root)
        .iter()
        .map(|note| super::naming_project(note))
        .collect();
    let mut notes = render_candidates(&found);
    check::push_list(&mut notes, "layout notes", &layout);
    let live = collection_addresses(root).len();
    let extra = Addendum {
        scope: format!(
            "check: {ROOT_LEDGER} ({dir}) and the root box. Scope: the ledger folder {dir}, the scripts in {SCRIPTS_DIR}/, the old folders of the box system ({old}) and the keys and readmes of {live} live {collections}; a cited target in another folder is not checked.",
            dir = loaded.dir,
            old = OLD_FOLDERS.map(|(old, _)| old).join(", "),
            collections = if live == 1 { "collection" } else { "collections" }
        ),
        lists: vec![
            ("entries with no topic", no_topic.clone()),
            ("root problems", problems.clone()),
        ],
        notes,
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
            ("layout_notes".to_string(), serde_json::json!(layout)),
        ]
        .into_iter()
        .collect(),
    };
    check::check_with(
        exe,
        &RepoGraph::new(root),
        ROOT_LEDGER,
        json,
        args,
        out,
        Some(&extra),
    )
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
                "mv .codescout/scripts .codescout/box/scripts",
            ),
            (
                ".codescout/templates",
                ".codescout/box/templates",
                "mv .codescout/templates .codescout/box/templates",
            ),
            (
                ".codescout/state",
                ".codescout/box/state",
                "mv .codescout/state .codescout/box/state",
            ),
        ] {
            let repo = repo_with(&[&format!("{old}/a")]);
            let then = if old.ends_with("/scripts") {
                "; then run codescout box migrate"
            } else {
                ""
            };
            assert_eq!(
                root_problems(repo.path()),
                [format!(
                    "{old} is the old place of {new}; move it from the repository root: mkdir -p .codescout/box && {mv}{then}"
                )],
                "{old}"
            );
        }
    }

    /// Only `OLD_STATE_DIR` and `OLD_FOLDERS` may name an old folder of the box system. A later
    /// change that read `.codescout/scripts`, `.codescout/templates` or `.codescout/state` again
    /// would add a second reader of a place that no longer holds anything.
    ///
    /// The scan reads every `.rs` file of `src/`, cuts each at its first `#[cfg(test)]`, and skips
    /// `tests.rs` files and comment lines. It expects the three constants in this file and no
    /// other hit. The count of three in this file is the witness: a needle that matches nothing
    /// would pass the second check alone.
    // mutation: write `".codescout/state"` into a string of another module outside its test code.
    #[test]
    fn only_the_old_folder_constants_name_an_old_folder() {
        fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    rs_files(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "tests.rs")
                {
                    out.push(path);
                }
            }
        }
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let own = src.join("cli/boxes/root.rs");
        let mut files = Vec::new();
        rs_files(&src, &mut files);
        assert!(
            files.len() >= 50,
            "the scan found only {} files",
            files.len()
        );
        let (mut in_own, mut elsewhere) = (0, Vec::new());
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let production = text.split("#[cfg(test)]").next().unwrap();
            for (n, line) in production.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for (old, _) in OLD_FOLDERS {
                    if line.contains(old) {
                        if *file == own {
                            in_own += 1;
                        } else {
                            elsewhere.push(format!("{}:{}", file.display(), n + 1));
                        }
                    }
                }
            }
        }
        assert_eq!(in_own, 3, "root.rs must hold the three constants once each");
        assert!(
            elsewhere.is_empty(),
            "an old folder of the box system is named outside `OLD_FOLDERS`: {elsewhere:?}"
        );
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
                ".codescout/state is the old place of .codescout/box/state; move it from the repository root: mkdir -p .codescout/box && mv .codescout/state .codescout/box/state; it holds pending records: run codescout box flush after the move"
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
                ".codescout/scripts and .codescout/box/scripts both exist; merge them by hand; then run codescout box migrate",
                ".codescout/state and .codescout/box/state both exist; merge them by hand; it holds pending records: run codescout box flush after merging them",
            ]
        );
        assert!(
            problems.iter().all(|p| !p.contains("git mv")),
            "{problems:?}"
        );
    }

    const SCRIPTS_CACHE: &str =
        ".codescout/scripts holds only cache files; remove it from the repository root: rm -rf .codescout/scripts";

    #[test]
    fn an_old_folder_of_cache_files_is_removed_whole_alone_or_beside_the_new_folder() {
        for cache in [
            ".codescout/scripts/frictions/__pycache__/find.cpython-312.pyc",
            ".codescout/scripts/__pycache__/a",
            ".codescout/scripts/frictions/find.pyc",
            ".codescout/scripts/frictions/find.pyo",
        ] {
            let repo = repo_with(&[cache]);
            assert_eq!(root_problems(repo.path()), [SCRIPTS_CACHE], "{cache}");
            let repo = repo_with(&[cache, ".codescout/box/scripts/frictions/find.py"]);
            assert_eq!(
                root_problems(repo.path()),
                [SCRIPTS_CACHE],
                "{cache} beside the new folder"
            );
        }
        let repo = repo_with(&[".codescout/templates/__pycache__/x.pyc"]);
        assert_eq!(
            root_problems(repo.path()),
            [".codescout/templates holds only cache files; remove it from the repository root: rm -rf .codescout/templates"]
        );
    }

    /// `git mv` moves only what git tracks, so the sentence names `git mv` for an old folder that
    /// holds a tracked file and `mv` for one that does not: a folder that was never committed, or
    /// one that holds nothing at all.
    // mutation: make `legacy_folder_problems` say `git mv` for the scripts and templates again.
    #[test]
    fn git_mv_is_named_only_for_an_old_folder_that_git_tracks() {
        let repo = repo_with(&[
            ".codescout/scripts/readme.md",
            ".codescout/templates/readme.md",
        ]);
        let git = |args: &[&str]| {
            let done = std::process::Command::new("git")
                .args(args)
                .current_dir(repo.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .status()
                .unwrap();
            assert!(done.success(), "git {args:?}");
        };
        let sentence_of = |old: &str| {
            legacy_folder_problems(repo.path())
                .into_iter()
                .find(|s| s.starts_with(&format!("{old} ")))
                .unwrap_or_else(|| panic!("no sentence for {old}"))
        };
        // Outside a repository nothing is tracked.
        for old in [".codescout/scripts", ".codescout/templates"] {
            let s = sentence_of(old);
            assert!(s.contains(&format!("&& mv {old} ")), "{s}");
            assert!(!s.contains("git mv"), "{s}");
        }
        // In a repository, a file that git does not track still leaves `mv`.
        git(&["init", "-q"]);
        assert!(!sentence_of(".codescout/scripts").contains("git mv"));
        // Only the folder with a tracked file gets `git mv`.
        git(&["add", "--", ".codescout/scripts/readme.md"]);
        let s = sentence_of(".codescout/scripts");
        assert!(s.contains("&& git mv .codescout/scripts "), "{s}");
        let s = sentence_of(".codescout/templates");
        assert!(s.contains("&& mv .codescout/templates "), "{s}");
        assert!(!s.contains("git mv"), "{s}");
    }

    /// The commands of a finding name a path under the repository, so each sentence says where to
    /// run it: the move and the removal of a folder that holds only cache files.
    // mutation: drop `from the repository root` from one of the two sentences.
    #[test]
    fn a_command_of_a_finding_says_where_to_run_it() {
        let repo = repo_with(&[
            ".codescout/scripts/readme.md",
            ".codescout/templates/frictions/__pycache__/a.pyc",
        ]);
        let sentences = legacy_folder_problems(repo.path());
        assert_eq!(sentences.len(), 2, "{sentences:?}");
        for s in &sentences {
            assert!(s.contains(" it from the repository root: "), "{s}");
        }
    }

    /// A folder with no file at all has no cache file to remove: it keeps the sentence of the move.
    #[test]
    fn an_old_folder_with_no_file_keeps_the_sentence_of_the_move() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".codescout/scripts/frictions")).unwrap();
        assert_eq!(
            root_problems(repo.path()),
            [
                ".codescout/scripts is the old place of .codescout/box/scripts; move it from the repository root: mkdir -p .codescout/box && mv .codescout/scripts .codescout/box/scripts; then run codescout box migrate"
            ]
        );
    }

    #[test]
    fn an_old_folder_with_one_real_file_keeps_the_sentences_of_the_move() {
        for real in [
            ".codescout/scripts/frictions/find.py",
            ".codescout/scripts/readme.md",
            ".codescout/scripts/frictions/find.pyc.bak",
        ] {
            let repo = repo_with(&[real, ".codescout/scripts/frictions/__pycache__/find.pyc"]);
            assert_eq!(
                root_problems(repo.path()),
                [
                    ".codescout/scripts is the old place of .codescout/box/scripts; move it from the repository root: mkdir -p .codescout/box && mv .codescout/scripts .codescout/box/scripts; then run codescout box migrate"
                ],
                "{real}"
            );
            let repo = repo_with(&[
                real,
                ".codescout/scripts/frictions/__pycache__/find.pyc",
                ".codescout/box/scripts/x.py",
            ]);
            assert_eq!(
                root_problems(repo.path()),
                [".codescout/scripts and .codescout/box/scripts both exist; merge them by hand; then run codescout box migrate"],
                "{real}"
            );
        }
    }

    /// The state folder keeps files of its own: a cache file there is not the old folder gone.
    #[test]
    fn an_old_state_folder_is_never_cache_only() {
        let repo = repo_with(&[".codescout/state/__pycache__/x.pyc"]);
        assert_eq!(
            root_problems(repo.path()),
            [
                ".codescout/state is the old place of .codescout/box/state; move it from the repository root: mkdir -p .codescout/box && mv .codescout/state .codescout/box/state"
            ]
        );
    }

    #[test]
    fn a_walk_past_the_bound_is_not_cache_only() {
        let repo = tempfile::tempdir().unwrap();
        let cache = repo.path().join(".codescout/scripts/__pycache__");
        std::fs::create_dir_all(&cache).unwrap();
        for i in 0..CACHE_WALK_ENTRIES {
            std::fs::write(cache.join(format!("f{i}.pyc")), "x").unwrap();
        }
        // Exactly the bound, plus the `__pycache__` folder itself, is one entry too many.
        assert_eq!(
            root_problems(repo.path()),
            [
                ".codescout/scripts is the old place of .codescout/box/scripts; move it from the repository root: mkdir -p .codescout/box && mv .codescout/scripts .codescout/box/scripts; then run codescout box migrate"
            ]
        );
        std::fs::remove_file(cache.join("f0.pyc")).unwrap();
        std::fs::remove_file(cache.join("f1.pyc")).unwrap();
        assert_eq!(root_problems(repo.path()), [SCRIPTS_CACHE]);
    }

    /// A link at an old path is removed with `rm`: `rm -rf` of it, with a slash, deletes its target.
    #[cfg(unix)]
    #[test]
    fn a_link_at_an_old_path_is_removed_with_rm() {
        for (old, new) in [
            (".codescout/scripts", "box/scripts"),
            (".codescout/templates", "box/templates"),
            (".codescout/state", "box/state"),
        ] {
            // A link to a folder that exists, and a link that points nowhere.
            for target_exists in [true, false] {
                let repo = repo_with(&[]);
                let target = repo.path().join(".codescout").join(new);
                if target_exists {
                    std::fs::create_dir_all(&target).unwrap();
                    std::fs::write(target.join("a"), "x\n").unwrap();
                }
                std::fs::create_dir_all(repo.path().join(".codescout")).unwrap();
                std::os::unix::fs::symlink(new, repo.path().join(old)).unwrap();
                assert_eq!(
                    root_problems(repo.path()),
                    [format!(
                        "{old} is a link; remove it from the repository root: rm {old}"
                    )],
                    "{old} {target_exists}"
                );
            }
        }
    }

    #[test]
    fn the_pointer_names_the_old_place_of_one_folder_or_nothing() {
        let repo = repo_with(&[".codescout/scripts/a"]);
        assert_eq!(
            old_place_pointer(repo.path(), OLD_SCRIPTS_DIR),
            "; .codescout/scripts is the old place of .codescout/box/scripts: run codescout box check"
        );
        assert_eq!(old_place_pointer(repo.path(), TEMPLATES_DIR), "");
        assert_eq!(old_folders_present(repo.path()), [".codescout/scripts"]);
        let repo = repo_with(&[".codescout/box/scripts/a"]);
        assert_eq!(old_place_pointer(repo.path(), OLD_SCRIPTS_DIR), "");
        assert!(old_folders_present(repo.path()).is_empty());
    }

    /// The refusal of `check` with no root ledger keeps its reason and adds one line per sentence;
    /// any other call, and a repository with no old folder, keep the reason alone.
    #[test]
    fn the_refusal_of_check_with_no_ledger_adds_a_line_per_old_folder() {
        let reason = format!(
            "this repository has no root ledger; make it with: codescout box new {ROOT_LEDGER_NAME} --title Runtime"
        );
        let asked = |verb: &str| root_form(call(verb, None, &[]));
        let bare = repo_with(&[]);
        assert_eq!(
            refusal(&asked("check"), bare.path(), false),
            Some(reason.clone())
        );
        let repo = repo_with(&[
            ".codescout/scripts/a.py",
            ".codescout/templates/__pycache__/x.pyc",
        ]);
        assert_eq!(
            refusal(&asked("check"), repo.path(), false),
            Some(format!(
                "{reason}\n{}\n{}",
                ".codescout/scripts is the old place of .codescout/box/scripts; move it from the repository root: mkdir -p .codescout/box && mv .codescout/scripts .codescout/box/scripts; then run codescout box migrate",
                ".codescout/templates holds only cache files; remove it from the repository root: rm -rf .codescout/templates"
            ))
        );
        assert_eq!(refusal(&asked("list"), repo.path(), false), Some(reason));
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

    const LEDGER_DIR: &str = "docs/boxes/runtime/runtime";

    /// A ledger readme with kinds `note` and `decision`, the fields `topics` and `not_a_box`, and
    /// the statuses `open` and `done`; `extra` is more frontmatter lines (`candidate_min`).
    fn ledger_readme(extra: &str) -> String {
        format!("---\ntitle: R\nlifetime: ledger\nentry_kinds: [note, decision]\nfields:\n  topics:\n    type: list\n  not_a_box:\n    type: scalar\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n{extra}---\n")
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
            "docs/boxes/runtime/readme.md".to_string(),
            crate::librarian::lifecycle::testkit::BOX,
        );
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
    fn the_topics_in_use_are_those_of_the_open_entries_most_held_first() {
        let mut entries = notes("g", 3, "2026-11-01", "gate");
        entries.extend(notes("d", 1, "2026-11-01", "docs, gate"));
        entries.extend(notes("x", 2, "2026-11-01", "Docs"));
        // A closed entry and one with no topic hold nothing.
        entries.push((
            "c".to_string(),
            ledger_entry("note", "done", "2026-11-01", "topics: [old]\n"),
        ));
        entries.push((
            "n".to_string(),
            ledger_entry("note", "open", "2026-11-01", ""),
        ));
        assert_eq!(
            open_topics(&ledger("", &entries)),
            [("gate".to_string(), 4), ("docs".to_string(), 3)]
        );
    }

    #[test]
    fn the_no_topic_note_names_the_fix_and_the_topics_in_use() {
        let note = no_topic_note(&[("gate".to_string(), 4), ("docs".to_string(), 3)]);
        assert!(
            note.starts_with("filed with no topic, and `codescout box check`"),
            "{note}"
        );
        assert!(
            note.contains(
                "`codescout box runtime/runtime edit <entry> '{\"fields\":{\"topics\":[\"<topic>\"]}}'`"
            ),
            "{note}"
        );
        assert!(note.contains("(in use: gate (4), docs (3))"), "{note}");
        assert!(no_topic_note(&[]).contains("(no topic is in use yet)"));
        // Past the limit the rest is counted, not listed.
        let many: Vec<(String, usize)> = (0..11).map(|i| (format!("t{i}"), 1)).collect();
        let note = no_topic_note(&many);
        assert!(note.contains("t7 (1), and 3 more)"), "{note}");
        assert!(!note.contains("t8"), "{note}");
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
            "2026-10-01-b".to_string(),
            ledger_entry(
                "note",
                "open",
                "2026-10-01",
                "topics: [gate]\narchived: 2026-10-02\n",
            ),
        ));
        let l = ledger("", &entries);
        let all = crate::librarian::lifecycle::table::rows(&l.tree, &l.address, true).unwrap();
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
        let named = super::super::in_project(Some(Path::new("a b")), || render_candidates(&found));
        assert_eq!(named.matches("codescout box --project 'a b' ").count(), 2);
        assert_eq!(named.replace(" --project 'a b'", ""), text);
        assert!(
            text.starts_with("box candidates (1):\n- gate: 5 open entries (g-1, g-2)\n"),
            "{text}"
        );
        assert!(
            text.contains("codescout box new <template> <box>/<collection> --title <title>"),
            "{text}"
        );
        // The root ledger's readme key: `[[runtime]]` names the box readme.
        assert!(
            text.contains("**Grown from:** [[runtime-runtime]]"),
            "{text}"
        );
        assert!(
            text.contains("`decision` entry with `not_a_box: <topic>` and a `topics` value"),
            "{text}"
        );
        assert!(
            text.contains("codescout box promote <entry> --to <box>/<collection>"),
            "{text}"
        );
        assert!(render_candidates(&[]).is_empty());
    }
}
