//! The read verbs of a box: `list`, `show` and `find`, and what they share: the rows of a box with
//! their liveness ([`rows`]), the resolution of an entry from a key or title fragment
//! ([`resolve`]) and the one-line clip of a title. They read the folder of the collection through
//! `load_collection_lenient` and the entry files in it, so they need no catalog, no server and no
//! Python. An entry file that cannot be read does not close the box: it is named, with its reason.
//! `find --meaning` is the one read that asks the semantic index: it goes through the `doc` door,
//! which is async ([`find_through`]), and takes no write lock.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};

use super::core::CORE;
use super::door::LibrarianDoor;
use super::names::collection_targets;
use super::not_done;
use super::topics::{declares_topics, topic_counts};
use crate::cli::hot_view::{not_shown, one_line, Outcome};
use crate::error::RecoverableError;
use crate::librarian::kg::datalog::{evaluate_kg, evaluate_work_dag, DagItemState, WorkDag};
use crate::librarian::kg::find_rank::{
    contains_phrase_or_compound, phrase_variants, rank_lexical_hits, rerank_meaning_hits,
    FindAuthorityIndex, LexicalHitInput,
};
use crate::librarian::kg::hydrate::{
    load_kg_input_readonly, load_local_entry_snapshot_from_conn, LocalEntrySnapshot,
};
use crate::librarian::kg::ontology::{classify_relation_label, EdgeOrigin, RelationDirection};
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::anchor::Anchor;
use crate::librarian::lifecycle::checks::local_target;
use crate::librarian::lifecycle::collection::{load_collection_lenient, LoadedCollection, Unread};
use crate::librarian::lifecycle::entry::{class_of, revisit_date, revisit_due};
pub(crate) use crate::librarian::lifecycle::listing::{rows, unparsed_only, unread_json, Row};
use crate::librarian::lifecycle::log::LogEvent;
use crate::librarian::lifecycle::ranking::{
    hint, rank_key_with_unblocks, rank_values_with_unblocks, EntryTimes,
};
use crate::librarian::lifecycle::relations::relations_outside_events;
use crate::librarian::lifecycle::schema::{FieldType, StatusClass, VIRTUAL_RANK_UNBLOCKS};
use crate::librarian::lifecycle::timeline::{self, anchor_reasons};
use crate::markdown::frontmatter;
use crate::markdown::headings::{extract_markdown_section, parse_all_headings, HeadingQuery};
use crate::memory::intent::boxes::{
    box_query, boxes_query, entry_section_heading, linked_worktree, normalise, DocDoor,
};

/// The longest title a `list` line shows, in characters, the `…` that marks a cut included.
const TITLE_CLIP: usize = 100;
/// The most entries a refusal to choose lists.
const TIE_LIST: usize = 8;
/// The most headings a `show` line lists, a miss and a missing `Now` section alike.
const HEADING_LIST: usize = 40;
/// The longest matching line a `find` hit shows, in characters, the `…` that marks a cut included.
const MATCH_CLIP: usize = 120;
/// The longest path an unread-file line shows, in characters, the `…` that marks a cut included.
pub(crate) const UNREAD_PATH_CLIP: usize = 200;
/// The longest reason `find` without a key gives for a box it could not search, in characters.
const REASON_CLIP: usize = 160;
/// The most topics the `topics:` line of `list` names; `--json` lists every one.
const TOPIC_LIST: usize = 20;

/// The usage line of the core verb `verb`, from the table that the card and `help` are built on.
fn usage(verb: &str) -> &'static str {
    CORE.iter().find(|v| v.name == verb).map_or("", |v| v.usage)
}
/// `args` without any `--json`, and whether the caller asked for JSON: `json`, or a `--json` found
/// among `args`. The parser takes every token after the first value of a verb as a value, so
/// `find x --json`, `list --all --json` and `show <entry> --full --json` bring the flag here.
pub(super) fn without_json(args: &[String], json: bool) -> (Vec<String>, bool) {
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let json = json || rest.len() != args.len();
    (rest, json)
}

/// `out` with what the call understood differently from how it was written: one `note: …` line
/// each after the answer, or `notes` in the object of `--json`, after the notes it already has. A
/// call with no note is `out` as it is. The decision "a box verb does what the agent meant" (adr box) is why a note is not a refusal.
pub(super) fn with_notes(mut out: Outcome, notes: &[String], json: bool) -> Outcome {
    if notes.is_empty() {
        return out;
    }
    let notes: Vec<String> = notes.iter().map(|n| super::naming_project(n)).collect();
    if json {
        if let Ok(serde_json::Value::Object(mut object)) =
            serde_json::from_str::<serde_json::Value>(out.stdout.trim())
        {
            match object.entry("notes").or_insert_with(|| json!([])) {
                serde_json::Value::Array(all) => all.extend(notes.iter().map(|n| json!(n))),
                other => *other = json!(notes),
            }
            out.stdout = format!("{}\n", serde_json::Value::Object(object));
            return out;
        }
    }
    if !out.stdout.is_empty() && !out.stdout.ends_with('\n') {
        out.stdout.push('\n');
    }
    for note in notes {
        out.stdout.push_str(&format!("note: {note}\n"));
    }
    out
}

/// `text` on one line (every control character, newline and tab included, and the Unicode line and
/// paragraph separators U+2028 and U+2029, which line-based readers split on, become a space) and
/// cut to [`TITLE_CLIP`] characters with `…`.
pub(crate) fn clipped(text: &str) -> String {
    clipped_to(text, TITLE_CLIP)
}

/// `text` on one line, as [`clipped`], and cut to `max` characters with `…`.
pub(crate) fn clipped_to(text: &str, max: usize) -> String {
    let flat = flattened(text);
    if flat.chars().count() <= max {
        return flat;
    }
    let mut cut: String = flat.chars().take(max - 1).collect();
    cut.push('…');
    cut
}

/// `text` with every control character (newline and tab included) and the Unicode line and
/// paragraph separators U+2028 and U+2029, which line-based readers split on, turned into a space.
pub(crate) fn flattened(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// `<path>: <reason>` of an unread file, on one line.
fn unread_line(file: &Unread) -> String {
    format!(
        "{}: {}",
        clipped_to(&file.rel_path, UNREAD_PATH_CLIP),
        clipped(&file.reason)
    )
}

/// The entry file of `loaded` that cannot be read, or that is a link to nothing, and that `wanted`
/// names: the file name without `.md` (the entry's key) equal to it in lowercase when `whole` is
/// set, holding it otherwise. The first in the order of [`LoadedCollection::not_read`].
fn unread_named<'a>(loaded: &'a LoadedCollection, wanted: &str, whole: bool) -> Option<&'a Unread> {
    let fragment = unbracketed(wanted).trim().to_lowercase();
    if fragment.is_empty() {
        return None;
    }
    loaded.not_read().into_iter().find(|u| {
        let name = u.rel_path.rsplit('/').next().unwrap_or(&u.rel_path);
        let stem = name.strip_suffix(".md").unwrap_or(name).to_lowercase();
        if whole {
            stem == fragment
        } else {
            stem.contains(&fragment)
        }
    })
}

/// The refusal for `wanted` naming the entry file `file`, which the box cannot read.
fn unread_refusal(wanted: &str, file: &Unread) -> String {
    format!(
        "{wanted:?} names the entry file {}, which cannot be read ({}); the other entries of the box can be shown",
        clipped_to(&file.rel_path, UNREAD_PATH_CLIP),
        clipped(&file.reason)
    )
}

/// `wanted` with a surrounding `[[ ]]` (a citation) dropped.
fn unbracketed(wanted: &str) -> &str {
    wanted
        .trim()
        .strip_prefix("[[")
        .and_then(|inner| inner.strip_suffix("]]"))
        .map_or(wanted, str::trim)
}

/// Where the live collections other than the root ledger hold an entry ([`other_collections_holding`]).
struct HeldElsewhere {
    /// The addresses of the collections that hold it.
    held: Vec<String>,
    /// How many collections were read.
    read: usize,
    /// The collections that cannot be loaded, and those with entry files that cannot be read, with
    /// their number: the entry may be there.
    not_read: Vec<String>,
}

/// The live collections other than the root ledger that hold the entry `wanted` names.
/// Collections are ranked as `resolve` ranks entries (the deciding rule first, a live pool over a
/// terminal one), and only those at the best rank are returned, so an exact key is not tied with a
/// longer key that holds it. An entry file that cannot be read ranks as `show` treats it: the first
/// when `wanted` is its whole key, the last when `wanted` is a part of it. The `show` of its
/// collection then says that it cannot be read.
fn other_collections_holding(root: &Path, wanted: &str) -> HeldElsewhere {
    let wanted = unbracketed(wanted);
    let (mut read, mut not_read) = (0, Vec::new());
    let mut held: Vec<((usize, bool), String)> = Vec::new();
    for (_, address) in collection_targets(root) {
        let address = address.to_string();
        if address == super::root::ROOT_LEDGER {
            continue;
        }
        let Ok(loaded) = load_collection_lenient(root, &address) else {
            not_read.push(address);
            continue;
        };
        read += 1;
        let unread = |whole| unread_named(&loaded, wanted, whole);
        let all = rows(&loaded);
        let rank = match unread(true) {
            Some(_) => Some((0, false)),
            None => ranked_pool(&all, wanted)
                .map(|(rank, _)| rank)
                .or_else(|| unread(false).map(|_| (usize::MAX, true))),
        };
        match (rank, loaded.not_read().len()) {
            (Some(rank), _) => held.push((rank, address)),
            (None, 0) => {}
            (None, 1) => not_read.push(format!("1 entry file of {address}")),
            (None, n) => not_read.push(format!("{n} entry files of {address}")),
        }
    }
    let best = held.iter().map(|(rank, _)| *rank).min();
    HeldElsewhere {
        held: held
            .into_iter()
            .filter(|(rank, _)| Some(*rank) == best)
            .map(|(_, address)| address)
            .collect(),
        read,
        not_read,
    }
}

/// The most matches in other collections that a miss names; more say nothing about where to look.
const ELSEWHERE_LIST: usize = 3;

/// `why`, the refusal of a miss of `wanted` in the collection `key`, with `; found in <collection>:
/// <entry>` when the other collections of `root` hold one to [`ELSEWHERE_LIST`] entries that
/// `wanted` names at the best rank. Any other refusal, and a `wanted` shorter than four
/// characters, is returned as it is.
pub(super) fn found_elsewhere(root: &Path, key: &str, wanted: &str, why: String) -> String {
    let wanted = unbracketed(wanted).trim();
    if !why.starts_with("no entry matches") || wanted.chars().count() < 4 {
        return why;
    }
    let own = load_collection_lenient(root, key).map(|c| c.dir).ok();
    let mut held: Vec<((usize, bool), String)> = Vec::new();
    for (_, address) in collection_targets(root) {
        let address = address.to_string();
        let Ok(loaded) = load_collection_lenient(root, &address) else {
            continue;
        };
        if own.as_ref() == Some(&loaded.dir) {
            continue;
        }
        let all = rows(&loaded);
        if let Some((rank, pool)) = ranked_pool(&all, wanted) {
            held.extend(
                pool.iter()
                    .map(|row| (rank, format!("{address}: {}", row.node.key))),
            );
        }
    }
    let best = held.iter().map(|(rank, _)| *rank).min();
    let found: Vec<String> = held
        .into_iter()
        .filter(|(rank, _)| Some(*rank) == best)
        .map(|(_, entry)| entry)
        .collect();
    if found.is_empty() || found.len() > ELSEWHERE_LIST {
        return why;
    }
    format!("{why}; found in {}", found.join(", "))
}

/// The entry that `wanted` names, with a surrounding `[[ ]]` dropped first. The first of four rules with a match decides: the key equal to
/// it; the key holding it; the normalised title equal to it normalised; the normalised title
/// holding it normalised. Under the deciding rule one live match wins over archived and terminal
/// ones, and two matches of the same liveness are a refusal that lists up to [`TIE_LIST`] of them.
/// Every refusal is one line; `key` is the box's key, which the refusals that point at `list --all`
/// print.
pub fn resolve<'a>(rows: &'a [Row<'a>], wanted: &str, key: &str) -> Result<&'a Row<'a>, String> {
    // A key copied from a citation or the hot view arrives as `[[key]]`: the entry it names is the
    // one the bare key names. The answer of every verb names the entry it found.
    let wanted = unbracketed(wanted);
    if wanted.trim().is_empty() {
        return Err(format!(
            "name an entry: a key, or a fragment of a key or a title; the box has {} entries, \
             list them with `codescout box {key} list --all`",
            rows.len()
        ));
    }
    match matching_pool(rows, wanted) {
        Some(pool) => match pool.as_slice() {
            [one] => Ok(one),
            many => Err(tie(wanted, many)),
        },
        None => Err(format!(
            "no entry matches {wanted:?} among the {} searched (live, terminal and archived); \
             list them with `codescout box {key} list --all`",
            rows.len()
        )),
    }
}

/// The entries that the deciding rule of [`resolve`] matches for `wanted`, live ones only when
/// there is one: `None` when no rule matches (or `wanted` is empty). One entry is the answer, more
/// are a tie.
pub(super) fn matching_pool<'a>(rows: &'a [Row<'a>], wanted: &str) -> Option<Vec<&'a Row<'a>>> {
    ranked_pool(rows, wanted).map(|(_, pool)| pool)
}

/// [`matching_pool`] with the rank that decided it: the index of the deciding rule and whether the
/// pool is terminal or archived only. A lower rank is a better match, so a rank compares across
/// collections as `resolve` compares within one.
fn ranked_pool<'a>(rows: &'a [Row<'a>], wanted: &str) -> Option<((usize, bool), Vec<&'a Row<'a>>)> {
    // A key is lowercase letters, digits and dashes, so a fragment of one is read in lowercase.
    let fragment = wanted.trim().to_lowercase();
    let title = normalise(wanted);
    if fragment.is_empty() {
        return None;
    }
    let fits = |rule: usize, row: &Row<'_>| -> bool {
        let entry_key = row.node.key.as_str();
        match rule {
            0 => entry_key == fragment,
            1 => entry_key.contains(&fragment),
            // A text with no letter or digit normalises to nothing, which every title holds.
            2 => !title.is_empty() && normalise(&row.node.meta.title) == title,
            _ => !title.is_empty() && normalise(&row.node.meta.title).contains(&title),
        }
    };
    for rule in 0..4 {
        let hits: Vec<&'a Row<'a>> = rows.iter().filter(|row| fits(rule, row)).collect();
        if hits.is_empty() {
            continue;
        }
        let live: Vec<&'a Row<'a>> = hits.iter().copied().filter(|row| row.live).collect();
        return Some(if live.is_empty() {
            ((rule, true), hits)
        } else {
            ((rule, false), live)
        });
    }
    None
}

/// The refusal for `wanted` fitting `many` entries equally well.
fn tie(wanted: &str, many: &[&Row<'_>]) -> String {
    let shown: Vec<String> = many
        .iter()
        .take(TIE_LIST)
        .map(|row| format!("{}  {}", row.node.key, clipped(&row.node.meta.title)))
        .collect();
    let more = match many.len().saturating_sub(TIE_LIST) {
        0 => String::new(),
        n => format!("; and {n} more"),
    };
    format!(
        "{wanted:?} fits {} entries equally well: {}{more}; name one by its whole key",
        many.len(),
        shown.join("; ")
    )
}

/// What `list` was asked for.
struct ListArgs {
    status: Option<String>,
    all: bool,
    /// Keep only actionable open work items whose `depends_on` / incoming `blocks` edges are all
    /// satisfied, breaking ties by descending transitive downstream `unblocks` count (§ 7).
    ready: bool,
    /// Include full markdown `body` on each entry object in `--json` output.
    full: bool,
    /// Keep the entries whose `tags` hold this word.
    tag: Option<String>,
    /// Keep the entries of these kinds (`--kind a,b`; a repeated flag adds kinds).
    kind: Vec<String>,
    /// Each `--<name> <value>` or `--<name>=<value>` that is none of the flags above, as written. `list`
    /// reads it as a filter on a field the box declares ([`resolve_fields`]).
    fields: Vec<(String, String)>,
}

/// Whether `args` contain `--ready`.
pub(super) fn asks_ready(args: &[String]) -> bool {
    args.iter().any(|a| a == "--ready")
}

/// The arguments after `list`, and the notes for what was read differently from how it was written:
/// a word that is none of the flags is ignored, a flag without its word is ignored, a flag given
/// twice keeps its last word. `list` is never refused for its arguments.
fn list_args(args: &[String]) -> (ListArgs, Vec<String>) {
    let mut out = ListArgs {
        status: None,
        all: false,
        ready: false,
        full: false,
        tag: None,
        kind: Vec::new(),
        fields: Vec::new(),
    };
    let mut notes = Vec::new();
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--all" => out.all = true,
            "--ready" => out.ready = true,
            "--full" => out.full = true,
            "--status" => set_status(&mut out.status, rest.next().map(String::as_str), &mut notes),
            "--tag" => set_tag(&mut out.tag, rest.next().map(String::as_str), &mut notes),
            "--kind" => set_kind(&mut out.kind, rest.next().map(String::as_str), &mut notes),
            other => match (
                other.strip_prefix("--status="),
                other.strip_prefix("--tag="),
                other.strip_prefix("--kind="),
            ) {
                (Some(word), _, _) => set_status(&mut out.status, Some(word), &mut notes),
                (_, Some(word), _) => set_tag(&mut out.tag, Some(word), &mut notes),
                (_, _, Some(word)) => set_kind(&mut out.kind, Some(word), &mut notes),
                (None, None, None) => {
                    let ignored = || {
                        format!(
                            "ignored {}: `list` takes --all, --ready, --full, --status S, --tag T, --kind K and \
                             --<field> V; `find <text>` looks for a text",
                            clipped(other)
                        )
                    };
                    let Some(flag) = other.strip_prefix("--").filter(|n| !n.is_empty()) else {
                        notes.push(ignored());
                        continue;
                    };
                    let (name, value) = match flag.split_once('=') {
                        Some((name, value)) => (name, Some(value)),
                        None => (
                            flag,
                            rest.next_if(|v| !v.starts_with("--")).map(String::as_str),
                        ),
                    };
                    match value.map(str::trim).filter(|v| !v.is_empty()) {
                        Some(value) => out.fields.push((name.to_string(), value.to_string())),
                        None => notes.push(ignored()),
                    }
                }
            },
        }
    }
    (out, notes)
}

/// Store the word of `--status` in `slot`. A word that is missing or empty is ignored, and a second
/// `--status` replaces the first; each says so in `notes`.
fn set_status(slot: &mut Option<String>, word: Option<&str>, notes: &mut Vec<String>) {
    let Some(word) = word.map(str::trim).filter(|w| !w.is_empty()) else {
        notes.push("`--status` had no status word; ignored".to_string());
        return;
    };
    if let Some(first) = slot.replace(word.to_string()) {
        notes.push(format!(
            "`--status` was given twice; used the last, {}, and not {}",
            clipped(word),
            clipped(&first)
        ));
    }
}

/// The declared status that `word` means: the status itself, or the one it equals without case, or
/// the only one it starts (`fixed` for `fixed-verified`). `None` when it fits none or fits more than
/// one.
fn resolve_status<'a>(
    statuses: impl Iterator<Item = &'a String> + Clone,
    word: &str,
) -> Option<&'a str> {
    let lower = word.to_lowercase();
    if let Some(exact) = statuses.clone().find(|s| s.as_str() == word) {
        return Some(exact.as_str());
    }
    if let Some(same) = statuses.clone().find(|s| s.to_lowercase() == lower) {
        return Some(same.as_str());
    }
    let mut starts = statuses.filter(|s| s.to_lowercase().starts_with(&lower));
    match (starts.next(), starts.next()) {
        (Some(only), None) if !lower.is_empty() => Some(only.as_str()),
        _ => None,
    }
}

/// Store the word of `--tag` in `slot`. A word that is missing or empty is ignored, and a second
/// `--tag` replaces the first; each says so in `notes`.
fn set_tag(slot: &mut Option<String>, word: Option<&str>, notes: &mut Vec<String>) {
    let Some(word) = word.map(str::trim).filter(|w| !w.is_empty()) else {
        notes.push("`--tag` had no tag word; ignored".to_string());
        return;
    };
    if let Some(first) = slot.replace(word.to_string()) {
        notes.push(format!(
            "`--tag` was given twice; used the last, {}, and not {}",
            clipped(word),
            clipped(&first)
        ));
    }
}

/// Whether the entry carries `tag` (any entry when `tag` is `None`).
fn has_tag(row: &Row<'_>, tag: Option<&str>) -> bool {
    tag.is_none_or(|t| row.node.meta.tags.iter().any(|x| x == t))
}

/// Whether `args` hold a filter that `find` also reads: `--tag`, `--kind` or `--status`, as a flag or
/// as `--flag=word`. A `list` without a box key that holds one is read as a `find` over every box.
pub(super) fn asks_a_filter(args: &[String]) -> bool {
    args.iter().any(|a| {
        ["--tag", "--kind", "--status"]
            .iter()
            .any(|f| a == f || a.strip_prefix(f).is_some_and(|rest| rest.starts_with('=')))
    })
}

/// Add the kinds of `--kind` to `slot`: the word is a list separated by commas, and a second
/// `--kind` adds to the first. A word that is missing or empty is ignored; each says so in `notes`.
fn set_kind(slot: &mut Vec<String>, word: Option<&str>, notes: &mut Vec<String>) {
    let kinds: Vec<&str> = word
        .map(|w| {
            w.split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if kinds.is_empty() {
        notes.push("`--kind` had no kind word; ignored".to_string());
        return;
    }
    for kind in kinds {
        if !slot.iter().any(|k| k.eq_ignore_ascii_case(kind)) {
            slot.push(kind.to_string());
        }
    }
}

/// Whether the entry is of one of `kinds` (any entry when `kinds` is empty), compared without case.
fn has_kind(row: &Row<'_>, kinds: &[String]) -> bool {
    kinds.is_empty()
        || kinds
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&row.node.meta.entry_kind))
}

/// Keep the `--<name> <value>` flags that name a field the box declares, under the declared spelling
/// of the name (read without case). A flag that names none is dropped, and `notes` says which fields
/// the box does declare.
fn resolve_fields(
    asked: Vec<(String, String)>,
    declared: &BTreeMap<String, FieldType>,
    notes: &mut Vec<String>,
) -> Vec<(String, String)> {
    let mut kept = Vec::new();
    for (name, value) in asked {
        match declared.keys().find(|d| d.eq_ignore_ascii_case(&name)) {
            Some(d) => kept.push((d.clone(), value)),
            None => {
                let names: Vec<&str> = declared.keys().map(String::as_str).collect();
                let fields = if names.is_empty() {
                    "it declares no field".to_string()
                } else {
                    format!("its fields are {}", names.join(", "))
                };
                notes.push(format!(
                    "ignored --{}: it is no flag of `list` and no field of this box; {fields}",
                    clipped(&name)
                ));
            }
        }
    }
    kept
}

/// Whether the entry's field `name` holds `value`, compared without case: a string or number equals
/// it, and a list holds it as an element. An entry without the field holds nothing.
fn holds_field(row: &Row<'_>, name: &str, value: &str) -> bool {
    let same = |v: &Value| match v {
        Value::String(s) => s.eq_ignore_ascii_case(value),
        Value::Number(n) => n.to_string() == value,
        _ => false,
    };
    match row.node.meta.fields.get(name) {
        Some(Value::Array(items)) => items.iter().any(same),
        Some(v) => same(v),
        None => false,
    }
}

/// The tags the entries of the box carry, sorted and without repeats, as the clause a refusal to find
/// anything adds: `tags in use: a, b`, or `no entry carries a tag`.
fn tags_in_use(rows: &[Row<'_>]) -> String {
    let mut tags: Vec<&str> = rows
        .iter()
        .flat_map(|row| row.node.meta.tags.iter().map(String::as_str))
        .collect();
    tags.sort_unstable();
    tags.dedup();
    if tags.is_empty() {
        "no entry carries a tag".to_string()
    } else {
        format!("tags in use: {}", tags.join(", "))
    }
}

/// The `topics:` line of `list`: each topic with its count, most held first, at most
/// [`TOPIC_LIST`] of them and then how many more; `topics: none` when no live entry holds one.
fn topics_line(topics: &[(String, usize)]) -> String {
    if topics.is_empty() {
        return "topics: none\n".to_string();
    }
    let mut named: Vec<String> = topics
        .iter()
        .take(TOPIC_LIST)
        .map(|(topic, count)| format!("{topic} ({count})"))
        .collect();
    if topics.len() > TOPIC_LIST {
        named.push(format!("and {} more", topics.len() - TOPIC_LIST));
    }
    format!("topics: {}\n", named.join(", "))
}

/// First prose sentence of a markdown entry body, skipping headings, blank lines, and rules.
pub(super) fn first_sentence(body: &str) -> Option<String> {
    let mut para = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if trimmed.starts_with('#') || trimmed == "---" || trimmed == "***" {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        para.push(trimmed);
    }
    if para.is_empty() {
        return None;
    }
    let joined = para.join(" ");
    let collapsed: String = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    // Cut at the first sentence terminator followed by whitespace or end-of-string.
    let bytes = collapsed.as_bytes();
    for (i, ch) in collapsed.char_indices() {
        if matches!(ch, '.' | '!' | '?') {
            let next = i + ch.len_utf8();
            if next == bytes.len() || bytes[next].is_ascii_whitespace() {
                return Some(collapsed[..next].to_string());
            }
        }
    }
    Some(collapsed)
}

/// Trimmed body of the entry's `Now` section, if present and non-empty.
pub(super) fn now_section(body: &str) -> Option<String> {
    let now = entry_section_heading(body, "Now")?;
    let occurrence = parse_all_headings(body)
        .iter()
        .filter(|h| h.text == now.text && h.line <= now.line)
        .count();
    let found =
        extract_markdown_section(body, HeadingQuery::new(&now.text, Some(occurrence))).ok()?;
    let text = found
        .content
        .split_once('\n')
        .map_or("", |(_, rest)| rest)
        .trim_matches('\n')
        .trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Unique session identifiers recorded in an entry's frontmatter `session` or `sessions` fields.
pub(super) fn entry_sessions(meta: &crate::librarian::lifecycle::entry::EntryMeta) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: &str| {
        let trimmed = s.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    };
    if let Some(s) = meta.fields.get("session").and_then(Value::as_str) {
        push(s);
    }
    if let Some(arr) = meta.fields.get("sessions").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                push(s);
            }
        }
    }
    out
}

/// The session that created the entry: the id in the actor `codescout:<id>` of the entry's first
/// `created` log item. `None` when there is no such item, the actor is not a codescout session, or
/// the id is empty or `anonymous`.
pub(super) fn entry_created_by(
    meta: &crate::librarian::lifecycle::entry::EntryMeta,
) -> Option<String> {
    let item = meta
        .log
        .iter()
        .find(|item| matches!(item.event, LogEvent::Created { .. }))?;
    let id = item.actor.strip_prefix("codescout:")?;
    (!id.is_empty() && id != "anonymous").then(|| id.to_string())
}

/// Read an entry file on disk, returning `(file_bytes, parsed_body)`.
pub(super) fn read_entry_body_and_bytes(root: &Path, rel_path: &str) -> (usize, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(root.join(rel_path)) else {
        return (0, None);
    };
    let bytes = raw.len();
    let body = crate::markdown::frontmatter::parse(&raw)
        .ok()
        .map(|(_, b)| b.to_string());
    (bytes, body)
}

/// `list`: the live entries of the box `key`, one line each, newest first, then a footer that
/// counts what is not shown and names the flag that shows it. `--status S` keeps one status (a
/// terminal one is shown when asked for by name; archived entries still need `--all`). Under a
/// filter the footer counts the matches instead of the live entries. `hidden` of `--json` counts,
/// filtered or not, what `--all` would add. An entry file that does not parse is counted in the
/// footer, which names `check`; an entry file that cannot be read is counted and named there with
/// its reason (and in `unread` of `--json`). A box whose schema declares `topics` as a list gets a
/// `topics:` line after the footer that sums the topics of its live entries ([`topics_line`]), and
/// `topics: [{topic, count}]` in `--json`.
pub fn list(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    list_in_with_dag(root, key, args, json, true, None)
}

/// [`list`] sharing a precomputed repository [`WorkDag`] across collections of a multi-collection box.
pub(super) fn list_with_dag(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    shared_dag: Option<&WorkDag>,
) -> Result<Outcome> {
    list_in_with_dag(root, key, args, json, true, shared_dag)
}

/// [`list`]; `has_check` says whether the box has `codescout box <key> check` to name for the files
/// that do not parse. Without it (a scratch box) the footer names the files instead.
pub(super) fn list_in(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    has_check: bool,
) -> Result<Outcome> {
    list_in_with_dag(root, key, args, json, has_check, None)
}

#[derive(Default, Clone, Copy)]
struct NonReadyBreakdown {
    waiting_on_deps: usize,
    dependency_abandoned: usize,
    taken: usize,
    blocked: usize,
}

impl NonReadyBreakdown {
    fn summary_clauses(self) -> Vec<String> {
        let mut clauses = Vec::new();
        if self.waiting_on_deps > 0 {
            clauses.push(format!("{} waiting on dependencies", self.waiting_on_deps));
        }
        if self.dependency_abandoned > 0 {
            clauses.push(format!(
                "{} blocked by abandoned dependencies",
                self.dependency_abandoned
            ));
        }
        if self.taken > 0 {
            clauses.push(format!("{} taken", self.taken));
        }
        if self.blocked > 0 {
            clauses.push(format!("{} blocked", self.blocked));
        }
        clauses
    }
}

fn row_is_settled_normative(
    schema: &crate::librarian::lifecycle::schema::CollectionSchema,
    row: &Row<'_>,
) -> bool {
    schema.judged().contains(&row.node.meta.entry_kind.as_str())
        && timeline::is_in_force_status(&row.node.meta.status)
}

fn classify_row_readiness(
    schema: &crate::librarian::lifecycle::schema::CollectionSchema,
    row: &Row<'_>,
    dag: Option<&WorkDag>,
    overlay_claimed: Option<&BTreeSet<String>>,
    breakdown: &mut NonReadyBreakdown,
) -> bool {
    let state = dag.and_then(|d| d.get_for_path_or_key(&row.node.rel_path, row.node.key.as_str()));
    classify_row_readiness_with_state(schema, row, state, overlay_claimed, breakdown)
}

fn classify_row_readiness_with_state(
    schema: &crate::librarian::lifecycle::schema::CollectionSchema,
    row: &Row<'_>,
    state: Option<&DagItemState>,
    overlay_claimed: Option<&BTreeSet<String>>,
    breakdown: &mut NonReadyBreakdown,
) -> bool {
    if row.node.archived || !row.live {
        return false;
    }
    if row_is_settled_normative(schema, row) {
        return false;
    }
    let class = class_of(schema, &row.node.meta);
    let status = row.node.meta.status.as_str();
    if status == "taken"
        || overlay_claimed.is_some_and(|claimed| claimed.contains(row.node.key.as_str()))
    {
        breakdown.taken += 1;
        return false;
    }
    if status == "blocked" || class == Some(StatusClass::Blocked) {
        breakdown.blocked += 1;
        return false;
    }
    if class != Some(StatusClass::Open) {
        return false;
    }
    if let Some(state) = state {
        if !state.dependency_abandoned.is_empty() {
            breakdown.dependency_abandoned += 1;
            return false;
        }
        if !state.dependencies_satisfied() {
            breakdown.waiting_on_deps += 1;
            return false;
        }
    }
    true
}

fn status_can_be_ready_in_schema(
    schema: &crate::librarian::lifecycle::schema::CollectionSchema,
    declared: &str,
) -> std::result::Result<(), String> {
    if declared == "taken" {
        return Err(
            "`taken` entries are already claimed (`--ready` lists unclaimed open items only)"
                .to_string(),
        );
    }
    if declared == "blocked" {
        return Err(
            "`blocked` entries are waiting on an external event or date (`--ready` lists unblocked open items only)"
                .to_string(),
        );
    }
    match schema.statuses.get(declared) {
        Some(StatusClass::Open) => {}
        Some(cls) => {
            let cls_name = match cls {
                StatusClass::Open => "open",
                StatusClass::Blocked => "blocked",
                StatusClass::Deferred => "deferred",
                StatusClass::Terminal => "terminal",
            };
            return Err(format!(
                "status `{declared}` has class `{cls_name}`, whereas `--ready` lists live `open` unblocked items only"
            ));
        }
        None => {
            return Err(format!("status `{declared}` is not declared"));
        }
    }
    let all_kinds_judged = !schema.entry_kinds.is_empty()
        && schema
            .entry_kinds
            .iter()
            .all(|k| schema.judged().contains(&k.as_str()));
    if all_kinds_judged && timeline::is_in_force_status(declared) {
        return Err(format!(
            "status `{declared}` is an already-settled in-force normative status, whereas `--ready` lists unstarted open work items only"
        ));
    }
    Ok(())
}

fn load_repo_work_dag(root: &Path) -> WorkDag {
    let kg = load_kg_input_readonly(root);
    evaluate_work_dag(&kg, &evaluate_kg(&kg))
}

fn list_in_with_dag(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    has_check: bool,
    shared_dag: Option<&WorkDag>,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let (mut opts, mut notes) = list_args(&args);
    if !json && opts.full {
        notes.push(
            "`--full` adds entry bodies to `--json` output only; pass `--json` or use `show <entry> --full`"
                .to_string(),
        );
    }
    if opts.ready && opts.all {
        notes.push("ignored --all: --ready lists live open unblocked items only".to_string());
    }
    let loaded = load_collection_lenient(root, key)?;
    let node = loaded.node();
    if let Some(word) = opts.status.clone() {
        match resolve_status(node.schema.statuses.keys(), &word) {
            Some(declared) => {
                if declared != word {
                    notes.push(format!("read the status {} as {declared}", clipped(&word)));
                }
                if opts.ready {
                    if let Err(why) = status_can_be_ready_in_schema(&node.schema, declared) {
                        return Ok(not_done(
                            json,
                            &format!(
                                "`--status {declared}` cannot be combined with `--ready` in `{key}`: {why}"
                            ),
                        ));
                    }
                }
                opts.status = Some(declared.to_string());
            }
            None => {
                let declared: Vec<&str> = node.schema.statuses.keys().map(String::as_str).collect();
                return Ok(not_done(
                    json,
                    &format!(
                        "{word:?} is not a status of `{key}`, and fits none of them; its statuses are {}",
                        declared.join(", ")
                    ),
                ));
            }
        }
    }
    let all = rows(&loaded);
    opts.fields = resolve_fields(
        std::mem::take(&mut opts.fields),
        &node.schema.fields,
        &mut notes,
    );

    // Load the repository KG WorkDag when `--ready` is requested or when the box's schema declares
    // virtual `unblocks` in `ranking.rank` (on repository boxes where `has_check` is true).
    let schema_uses_unblocks = node
        .schema
        .ranking
        .rank
        .iter()
        .any(|t| !node.schema.fields.contains_key(&t.name) && t.name == VIRTUAL_RANK_UNBLOCKS);
    let owned_dag = if shared_dag.is_none() && has_check && (opts.ready || schema_uses_unblocks) {
        Some(load_repo_work_dag(root))
    } else {
        None
    };
    let dag = shared_dag.or(owned_dag.as_ref());
    let overlay_claimed = (has_check && opts.ready).then(|| {
        let overlay_ctx = crate::librarian::kg::overlay::OverlayContext::from_env();
        crate::librarian::kg::overlay::active_claimed_keys_readonly(root, &overlay_ctx)
    });

    // What the box shows unless asked for more: live entries; by status, every entry not archived.
    // Under `--ready`, only live non-archived entries can ever be ready.
    let searched = |row: &Row<'_>| {
        if opts.ready {
            return row.live && !row.node.archived;
        }
        opts.all
            || if opts.status.is_some() {
                !row.node.archived
            } else {
                row.live
            }
    };
    // The status and the tag asked for, when there are any: the rows of other statuses or other tags
    // are not what `--all` would add, so they are counted in neither hidden number.
    let asked_for = |row: &Row<'_>| {
        opts.status
            .as_deref()
            .is_none_or(|word| row.node.meta.status == word)
            && has_tag(row, opts.tag.as_deref())
            && has_kind(row, &opts.kind)
            && opts
                .fields
                .iter()
                .all(|(name, value)| holds_field(row, name, value))
    };

    let mut breakdown = NonReadyBreakdown::default();
    let mut shown: Vec<&Row<'_>> = Vec::new();
    for row in &all {
        if !searched(row) || !asked_for(row) {
            continue;
        }
        if opts.ready
            && !classify_row_readiness(
                &node.schema,
                row,
                dag,
                overlay_claimed.as_ref(),
                &mut breakdown,
            )
        {
            continue;
        }
        shown.push(row);
    }

    let ranking = &node.schema.ranking;
    let fields = &node.schema.fields;
    let unblocks_of = |row: &Row<'_>| -> usize {
        dag.map_or(0, |d| {
            d.unblocks_for_path_or_key(&row.node.rel_path, row.node.key.as_str())
        })
    };
    if opts.ready {
        // In `--ready`: declared `sink` & `rank` first (using virtual `unblocks` if declared),
        // then highest transitive downstream `unblocks` count, preserving newest-first `rows` order
        // on ties. Boxes with no `ranking` still break ties by `Reverse(unblocks)`.
        shown.sort_by_cached_key(|row| {
            let unb = unblocks_of(row);
            (
                !row.live,
                rank_key_with_unblocks(
                    ranking,
                    fields,
                    &row.node.meta.status,
                    &EntryTimes::of_meta(&row.node.meta, node.schema.stale_after_days),
                    &row.node.meta.fields,
                    unb,
                ),
                std::cmp::Reverse(unb),
            )
        });
    } else if !ranking.is_empty() {
        shown.sort_by_cached_key(|row| {
            let unb = unblocks_of(row);
            (
                !row.live,
                rank_key_with_unblocks(
                    ranking,
                    fields,
                    &row.node.meta.status,
                    &EntryTimes::of_meta(&row.node.meta, node.schema.stale_after_days),
                    &row.node.meta.fields,
                    unb,
                ),
            )
        });
    }
    let live = all.iter().filter(|row| row.live).count();
    // A row that is not live and not archived is terminal.
    let hidden_terminal = all
        .iter()
        .filter(|row| asked_for(row) && !searched(row) && !row.node.archived)
        .count();
    let hidden_archived = all
        .iter()
        .filter(|row| asked_for(row) && !searched(row) && row.node.archived)
        .count();
    // The topics in use, for a box that declares them: the live entries, whatever was asked for.
    let topics = declares_topics(&node.schema)
        .then(|| topic_counts(all.iter().filter(|row| row.live).map(|row| &row.node.meta)));

    let stdout = if json {
        let entries: Vec<_> = shown
            .iter()
            .map(|row| {
                let (bytes, body) = read_entry_body_and_bytes(root, &row.node.rel_path);
                let now = body.as_deref().and_then(now_section);
                let summary = body.as_deref().and_then(first_sentence);
                let sessions = entry_sessions(&row.node.meta);
                let mut anchors: Vec<String> =
                    row.node.meta.anchors.iter().map(Anchor::render).collect();
                if !has_check && anchors.is_empty() {
                    if let Some(ref b) = body {
                        anchors = super::scratch::extract_scratch_anchors_and_rels(b).0;
                    }
                }
                let unb = unblocks_of(row);
                let mut entry = json!({
                    "key": row.node.key.as_str(),
                    "status": row.node.meta.status,
                    "title": row.node.meta.title,
                    "kind": row.node.meta.entry_kind,
                    "created": row.node.meta.created.to_string(),
                    "status_since": row.node.meta.status_since.to_string(),
                    "path": row.node.rel_path,
                    "archived": row.node.archived,
                    "tags": row.node.meta.tags,
                    "anchors": anchors,
                    "fields": row.node.meta.fields,
                    "bytes": bytes,
                    "now": now,
                    "sessions": sessions,
                    "created_by": entry_created_by(&row.node.meta),
                    "summary": summary,
                });
                if opts.full {
                    entry["body"] = json!(body);
                }
                if opts.ready || unb > 0 {
                    entry["unblocks"] = json!(unb);
                }
                let values = rank_values_with_unblocks(
                    ranking,
                    fields,
                    &EntryTimes::of_meta(&row.node.meta, node.schema.stale_after_days),
                    &row.node.meta.fields,
                    unb,
                );
                if !values.is_empty() {
                    entry["rank"] = json!(values);
                }
                if let Some(hint) = hint(ranking, &row.node.meta.status) {
                    entry["hint"] = json!(hint);
                }
                entry
            })
            .collect();
        let mut value = json!({
            "schema_version": super::READ_SCHEMA_VERSION,
            "shown": true,
            "key": key,
            "tag": opts.tag,
            "entries": entries,
            "hidden": {"terminal": hidden_terminal, "archived": hidden_archived},
            "unparsed": unparsed_only(&loaded),
            "unread": unread_json(loaded.not_read()),
        });
        if opts.ready {
            value["ready"] = json!(true);
        }
        if let Some(topics) = &topics {
            value["topics"] = topics
                .iter()
                .map(|(topic, count)| json!({"topic": topic, "count": count}))
                .collect();
        }
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for row in &shown {
            let unb = unblocks_of(row);
            let values = rank_values_with_unblocks(
                ranking,
                fields,
                &EntryTimes::of_meta(&row.node.meta, node.schema.stale_after_days),
                &row.node.meta.fields,
                unb,
            );
            let values = if values.is_empty() {
                String::new()
            } else {
                format!("{}  ", values.join(" "))
            };
            let unblocks_note = if opts.ready && unb > 0 && !schema_uses_unblocks {
                format!(" (unblocks {unb})")
            } else {
                String::new()
            };
            let hint = hint(ranking, &row.node.meta.status)
                .map(|h| format!(" — {h}"))
                .unwrap_or_default();
            text.push_str(&format!(
                "{}  {}  {values}{}{unblocks_note}{hint}\n",
                row.node.key,
                row.node.meta.status,
                clipped(&row.node.meta.title)
            ));
        }
        // What the filters ask for, in words; empty when `list` has no filter.
        let mut parts: Vec<String> = Vec::new();
        if let Some(word) = &opts.status {
            parts.push(format!("the status {word}"));
        }
        if let Some(tag) = &opts.tag {
            parts.push(format!("the tag {tag}"));
        }
        if !opts.kind.is_empty() {
            parts.push(format!("the kind {}", opts.kind.join(" or ")));
        }
        for (name, value) in &opts.fields {
            parts.push(format!("{name} {value}"));
        }
        let asked = parts.join(" and ");
        if opts.ready {
            let searched_count = all.iter().filter(|row| searched(row)).count();
            let clauses = breakdown.summary_clauses();
            if shown.is_empty() {
                let why = if clauses.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", clauses.join(", "))
                };
                if asked.is_empty() {
                    text.push_str(&format!(
                        "no entry is ready among the {searched_count} live entries searched{why}\n"
                    ));
                } else {
                    text.push_str(&format!(
                        "no entry is ready with {asked} among the {searched_count} live entries searched{why}"
                    ));
                    if opts.tag.is_some() {
                        text.push_str(&format!("; {}", tags_in_use(&all)));
                    }
                    text.push('\n');
                }
            }
            let detail = if clauses.is_empty() {
                String::new()
            } else {
                format!("; {}", clauses.join(", "))
            };
            if asked.is_empty() {
                text.push_str(&format!(
                    "{} of {} entries are ready{detail}\n",
                    shown.len(),
                    all.len()
                ));
            } else {
                text.push_str(&format!(
                    "{} of {} entries are ready and have {asked}{detail}\n",
                    shown.len(),
                    all.len()
                ));
            }
        } else {
            if shown.is_empty() && !asked.is_empty() {
                let searched_count = all.iter().filter(|row| searched(row)).count();
                text.push_str(&format!(
                    "no entry has {asked} among the {searched_count} entries searched"
                ));
                if opts.tag.is_some() {
                    text.push_str(&format!("; {}", tags_in_use(&all)));
                }
                if hidden_archived > 0 {
                    text.push_str(&format!(
                        "; --all searches the {hidden_archived} archived ones too"
                    ));
                }
                text.push('\n');
            }
            if asked.is_empty() {
                let tail = if opts.all {
                    "all shown".to_string()
                } else {
                    format!(
                        "{hidden_terminal} terminal and {hidden_archived} archived are not shown (--all)"
                    )
                };
                text.push_str(&format!("{live} live of {} entries; {tail}\n", all.len()));
            } else {
                // A filtered list counts its matches, shown or not, and names only a class that
                // hides one: `0 terminal` under `--status open` reads as a box with none.
                let matched = all.iter().filter(|row| asked_for(row)).count();
                let hidden: Vec<String> =
                    [(hidden_terminal, "terminal"), (hidden_archived, "archived")]
                        .iter()
                        .filter(|(count, _)| *count > 0)
                        .map(|(count, class)| format!("{count} {class}"))
                        .collect();
                let tail = if hidden.is_empty() {
                    String::new()
                } else {
                    format!("; {} of them not shown (--all)", hidden.join(" and "))
                };
                text.push_str(&format!(
                    "{matched} of {} entries have {asked}{tail}\n",
                    all.len()
                ));
            }
        }
        if let Some(topics) = &topics {
            text.push_str(&topics_line(topics));
        }
        let unparsed = unparsed_only(&loaded);
        if !unparsed.is_empty() {
            let next = if has_check {
                format!("{} {key} check", super::box_command())
            } else {
                let files: Vec<String> = unparsed
                    .iter()
                    .map(|f| root.join(f.as_str()).display().to_string())
                    .collect();
                format!("{}; fix or remove them", files.join(", "))
            };
            text.push_str(&format!("{} files do not parse: {next}\n", unparsed.len()));
        }
        let not_read = loaded.not_read();
        if !not_read.is_empty() {
            let files = if not_read.len() == 1 { "file" } else { "files" };
            text.push_str(&format!("{} {files} not read:\n", not_read.len()));
            for file in not_read {
                text.push_str(&format!("  {}\n", unread_line(file)));
            }
        }
        text
    };
    Ok(with_notes(Outcome { code: 0, stdout }, &notes, json))
}

/// Keyless `codescout box list --ready`: sweep ready work items across every live collection of
/// `root` without requiring `runtime/runtime` (§ 7). Returns exit 2 `not_shown` writing 0 files on
/// an uninitialized repository with zero collections.
pub fn list_ready_all(root: &Path, args: &[String], json: bool) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let targets = collection_targets(root);
    if targets.is_empty() {
        return Ok(not_shown(json, "no boxes in this repository"));
    }
    let (opts, mut notes) = list_args(&args);
    if !json && opts.full {
        notes.push(
            "`--full` adds entry bodies to `--json` output only; pass `--json` or use `show <entry> --full`"
                .to_string(),
        );
    }
    if opts.all {
        notes.push("ignored --all: --ready lists live open unblocked items only".to_string());
    }
    if !opts.fields.is_empty() {
        let names: Vec<String> = opts.fields.iter().map(|(k, _)| format!("--{k}")).collect();
        notes.push(format!(
            "ignored {}: box-specific field filters apply when naming a box (`codescout box <key> list --ready`)",
            names.join(", ")
        ));
    }

    let dag = load_repo_work_dag(root);
    let overlay_ctx = crate::librarian::kg::overlay::OverlayContext::from_env();
    let overlay_claimed =
        crate::librarian::kg::overlay::active_claimed_keys_readonly(root, &overlay_ctx);
    let mut boxes_searched = 0usize;
    let mut total_entries = 0usize;
    let mut live_searched = 0usize;
    let mut status_matched_any_box = false;
    let mut status_ready_capable_in_any_box = false;
    let mut last_status_contradiction = String::new();
    let mut breakdown = NonReadyBreakdown::default();
    let mut unparsed_all: Vec<String> = Vec::new();
    let mut unread_all: Vec<Value> = Vec::new();
    let mut unread_lines: Vec<(String, String)> = Vec::new();

    struct ReadyItem {
        sunk: bool,
        unblocks: usize,
        text_line: String,
        json_entry: Value,
    }
    let mut ready_items: Vec<ReadyItem> = Vec::new();

    for (box_target, address) in &targets {
        let addr_str = address.to_string();
        let Ok(loaded) = load_collection_lenient(root, &addr_str) else {
            continue;
        };
        boxes_searched += 1;
        let node = loaded.node();
        let all = rows(&loaded);
        total_entries += all.len();
        unparsed_all.extend(unparsed_only(&loaded).into_iter().cloned());
        for u in loaded.not_read() {
            unread_lines.push((box_target.clone(), unread_line(u)));
        }
        unread_all.extend(unread_json(loaded.not_read()).into_iter().map(|mut u| {
            u["box"] = json!(box_target);
            u
        }));

        let status_filter = match opts.status.as_deref() {
            None => None,
            Some(word) => match resolve_status(node.schema.statuses.keys(), word) {
                Some(declared) => {
                    status_matched_any_box = true;
                    match status_can_be_ready_in_schema(&node.schema, declared) {
                        Ok(()) => {
                            status_ready_capable_in_any_box = true;
                            Some(declared.to_string())
                        }
                        Err(why) => {
                            if last_status_contradiction.is_empty() {
                                last_status_contradiction = why;
                            }
                            continue;
                        }
                    }
                }
                None => continue,
            },
        };

        let mut coll_shown: Vec<&Row<'_>> = Vec::new();
        for row in &all {
            if !row.live || row.node.archived {
                continue;
            }
            if status_filter
                .as_deref()
                .is_some_and(|w| row.node.meta.status != w)
                || !has_tag(row, opts.tag.as_deref())
                || !has_kind(row, &opts.kind)
            {
                continue;
            }
            live_searched += 1;
            if classify_row_readiness(
                &node.schema,
                row,
                Some(&dag),
                Some(&overlay_claimed),
                &mut breakdown,
            ) {
                coll_shown.push(row);
            }
        }

        let ranking = &node.schema.ranking;
        let fields = &node.schema.fields;
        let schema_uses_unblocks = ranking
            .rank
            .iter()
            .any(|t| !fields.contains_key(&t.name) && t.name == VIRTUAL_RANK_UNBLOCKS);
        coll_shown.sort_by_cached_key(|row| {
            let unb = dag.unblocks_for_path_or_key(&row.node.rel_path, row.node.key.as_str());
            (
                rank_key_with_unblocks(
                    ranking,
                    fields,
                    &row.node.meta.status,
                    &EntryTimes::of_meta(&row.node.meta, node.schema.stale_after_days),
                    &row.node.meta.fields,
                    unb,
                ),
                std::cmp::Reverse(unb),
            )
        });

        for row in coll_shown {
            let unb = dag.unblocks_for_path_or_key(&row.node.rel_path, row.node.key.as_str());
            let sunk = ranking.sink.iter().any(|s| s == &row.node.meta.status);
            let values = rank_values_with_unblocks(
                ranking,
                fields,
                &EntryTimes::of_meta(&row.node.meta, node.schema.stale_after_days),
                &row.node.meta.fields,
                unb,
            );
            let values_prefix = if values.is_empty() {
                String::new()
            } else {
                format!("{}  ", values.join(" "))
            };
            let unblocks_note = if unb > 0 && !schema_uses_unblocks {
                format!(" (unblocks {unb})")
            } else {
                String::new()
            };
            let hint_suffix = hint(ranking, &row.node.meta.status)
                .map(|h| format!(" — {h}"))
                .unwrap_or_default();
            let text_line = format!(
                "{box_target}  {}  {}  {values_prefix}{}{unblocks_note}{hint_suffix}\n",
                row.node.key,
                row.node.meta.status,
                clipped(&row.node.meta.title)
            );
            let json_entry = if json {
                let (bytes, body) = read_entry_body_and_bytes(root, &row.node.rel_path);
                let now = body.as_deref().and_then(now_section);
                let summary = body.as_deref().and_then(first_sentence);
                let sessions = entry_sessions(&row.node.meta);
                let anchors: Vec<String> =
                    row.node.meta.anchors.iter().map(Anchor::render).collect();
                let mut entry = json!({
                    "box": box_target,
                    "key": row.node.key.as_str(),
                    "status": row.node.meta.status,
                    "title": row.node.meta.title,
                    "kind": row.node.meta.entry_kind,
                    "created": row.node.meta.created.to_string(),
                    "status_since": row.node.meta.status_since.to_string(),
                    "path": row.node.rel_path,
                    "archived": row.node.archived,
                    "tags": row.node.meta.tags,
                    "anchors": anchors,
                    "fields": row.node.meta.fields,
                    "bytes": bytes,
                    "now": now,
                    "sessions": sessions,
                    "created_by": entry_created_by(&row.node.meta),
                    "summary": summary,
                    "unblocks": unb,
                });
                if opts.full {
                    entry["body"] = json!(body);
                }
                if !values.is_empty() {
                    entry["rank"] = json!(values);
                }
                if let Some(h) = hint(ranking, &row.node.meta.status) {
                    entry["hint"] = json!(h);
                }
                entry
            } else {
                Value::Null
            };
            ready_items.push(ReadyItem {
                sunk,
                unblocks: unb,
                text_line,
                json_entry,
            });
        }
    }

    if let Some(word) = opts.status.as_deref() {
        if !status_matched_any_box {
            return Ok(not_done(
                json,
                &format!("{word:?} is not a declared status of any box in this repository"),
            ));
        }
        if !status_ready_capable_in_any_box {
            return Ok(not_done(
                json,
                &format!("`--status {word}` cannot be combined with `--ready`: {last_status_contradiction}"),
            ));
        }
    }

    // Order across all boxes by non-sunk first, then highest downstream `unblocks` fanout, keeping
    // each collection's internal severity/rank order on ties.
    ready_items.sort_by_key(|item| (item.sunk, std::cmp::Reverse(item.unblocks)));

    let stdout = if json {
        let entries: Vec<Value> = ready_items.into_iter().map(|i| i.json_entry).collect();
        let value = json!({
            "schema_version": super::READ_SCHEMA_VERSION,
            "shown": true,
            "ready": true,
            "tag": opts.tag,
            "boxes_searched": boxes_searched,
            "entries": entries,
            "non_ready": {
                "waiting_on_dependencies": breakdown.waiting_on_deps,
                "dependency_abandoned": breakdown.dependency_abandoned,
                "taken": breakdown.taken,
                "blocked": breakdown.blocked,
            },
            "unparsed": unparsed_all,
            "unread": unread_all,
        });
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for item in &ready_items {
            text.push_str(&item.text_line);
        }
        let mut filter_parts: Vec<String> = Vec::new();
        if let Some(word) = &opts.status {
            filter_parts.push(format!("the status {word}"));
        }
        if let Some(tag) = &opts.tag {
            filter_parts.push(format!("the tag {tag}"));
        }
        if !opts.kind.is_empty() {
            filter_parts.push(format!("the kind {}", opts.kind.join(" or ")));
        }
        let asked = filter_parts.join(" and ");
        let boxes_word = if boxes_searched == 1 { "box" } else { "boxes" };
        let clauses = breakdown.summary_clauses();
        if ready_items.is_empty() {
            let why = if clauses.is_empty() {
                String::new()
            } else {
                format!(" ({})", clauses.join(", "))
            };
            if asked.is_empty() {
                text.push_str(&format!(
                    "no entry is ready among the {live_searched} live entries searched across {boxes_searched} {boxes_word}{why}\n"
                ));
            } else {
                text.push_str(&format!(
                    "no entry is ready with {asked} among the {live_searched} live entries searched across {boxes_searched} {boxes_word}{why}\n"
                ));
            }
        }
        let detail = if clauses.is_empty() {
            String::new()
        } else {
            format!("; {}", clauses.join(", "))
        };
        if asked.is_empty() {
            text.push_str(&format!(
                "{} of {total_entries} entries across {boxes_searched} {boxes_word} are ready{detail}\n",
                ready_items.len()
            ));
        } else {
            text.push_str(&format!(
                "{} of {total_entries} entries across {boxes_searched} {boxes_word} are ready and have {asked}{detail}\n",
                ready_items.len()
            ));
        }
        for (box_name, line) in &unread_lines {
            text.push_str(&format!("not read: {box_name}: {line}\n"));
        }
        text
    };
    Ok(with_notes(Outcome { code: 0, stdout }, &notes, json))
}
/// `show`: the entry of the box `key` that `args` names.
pub fn show(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    show_in(root, key, key, args, json, false, None)
}

/// [`show`] whose refusals name the box as `named` (a scratch box of another session is
/// `scratch --session <id>`).
pub(super) fn show_named(
    root: &Path,
    key: &str,
    named: &str,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    show_in(root, key, named, args, json, false, Some(root))
}

/// The keyless `show`: [`show`] on the root ledger, and a name the ledger does not hold is looked
/// for in the other collections ([`other_collections_holding`]). So is any name when the repository
/// has no root ledger; one that is there and cannot be loaded is an error.
pub fn show_keyless(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    show_in(root, key, key, args, json, true, None)
}

/// The keyless `show` of `wanted`, which the root ledger does not hold, when `elsewhere` holds it:
/// one collection is the one meant, so its own `show` answers, a tie between its entries included,
/// and the answer says where; several are a refusal that names each. `None` when none holds it.
fn show_elsewhere(
    root: &Path,
    wanted: &str,
    elsewhere: &HeldElsewhere,
    args: &[String],
    json: bool,
) -> Result<Option<Outcome>> {
    match elsewhere.held.as_slice() {
        [] => Ok(None),
        [address] => {
            let mut out = show(root, address, args, json)?;
            if json {
                if let Ok(serde_json::Value::Object(mut object)) =
                    serde_json::from_str::<serde_json::Value>(out.stdout.trim())
                {
                    object.insert("understood".to_string(), json!(address));
                    out.stdout = format!("{}\n", serde_json::Value::Object(object));
                }
            } else {
                out.stdout = format!("understood: {address}\n{}", out.stdout);
            }
            Ok(Some(out))
        }
        held => Ok(Some(not_done(
            json,
            &format!(
                "{wanted:?} fits entries of several collections: {}; \
                 name one: `codescout box <box>/<collection> show <entry>`",
                held.join(", ")
            ),
        ))),
    }
}

/// The keyless `show` of a repository that has no root ledger: the other collections are all there
/// is to look in. A miss says how many were searched and names what could not be read. With no
/// collection at all the remedy is to make the ledger.
fn show_with_no_ledger(root: &Path, wanted: &str, args: &[String], json: bool) -> Result<Outcome> {
    use super::root::{no_root_ledger, NO_LEDGER};
    if collection_targets(root).is_empty() {
        return Ok(not_done(json, &no_root_ledger()));
    }
    const FIND: &str = "use `codescout box find \"<title or body fragment>\"`, then `codescout box <box>/<collection> show <entry>`";
    if unbracketed(wanted).trim().is_empty() {
        return Ok(not_done(
            json,
            &format!("{NO_LEDGER}; name an entry: {FIND}"),
        ));
    }
    let elsewhere = other_collections_holding(root, wanted);
    if let Some(out) = show_elsewhere(root, wanted, &elsewhere, args, json)? {
        return Ok(out);
    }
    let HeldElsewhere { read, not_read, .. } = elsewhere;
    let not_read = if not_read.is_empty() {
        String::new()
    } else {
        format!("; not read: {}", not_read.join(", "))
    };
    Ok(not_done(
        json,
        &format!(
            "{NO_LEDGER}; no entry matches {wanted:?} in the {read} collection{} searched{not_read}; {FIND}",
            if read == 1 { "" } else { "s" }
        ),
    ))
}

/// `show` of the box `key`, which its refusals name `named`; `widen` lets a miss of the root ledger
/// be answered by the one collection that holds the name. `path_base` is the folder the box lives in
/// when that is not the checkout (a scratch box): the `path` of the entry is then printed in full, as
/// a path the agent can open; with `None` it is relative to `root`, the checkout.
fn show_in(
    root: &Path,
    key: &str,
    named: &str,
    args: &[String],
    json: bool,
    widen: bool,
    path_base: Option<&Path>,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let (opts, notes) = match show_args(&args) {
        Ok(parsed) => parsed,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let loaded = match load_collection_lenient(root, key) {
        Err(e) if widen && e.is_missing() => {
            return show_with_no_ledger(root, &opts.entry, &args, json);
        }
        loaded => loaded?,
    };
    let all = rows(&loaded);
    // An entry file that was not read has no row. A name that is its whole key is refused as such
    // before any fragment of another entry's key is tried.
    if let Some(file) = unread_named(&loaded, &opts.entry, true) {
        return Ok(not_done(json, &unread_refusal(&opts.entry, file)));
    }
    let row = match resolve(&all, &opts.entry, named) {
        Ok(row) => row,
        Err(why) => {
            // A fragment that fits no entry at all but fits an unread file is that file's. A tie
            // between entries stays a tie: the unread file does not hide it.
            if matching_pool(&all, &opts.entry).is_none() {
                if let Some(file) = unread_named(&loaded, &opts.entry, false) {
                    return Ok(not_done(json, &unread_refusal(&opts.entry, file)));
                }
                if widen && key == super::root::ROOT_LEDGER && !opts.entry.trim().is_empty() {
                    let wanted = &opts.entry;
                    let elsewhere = other_collections_holding(root, wanted);
                    if let Some(out) = show_elsewhere(root, wanted, &elsewhere, &args, json)? {
                        return Ok(out);
                    }
                    return Ok(not_done(
                        json,
                        &format!(
                            "no entry matches {wanted:?} in {key} ({} live, terminal and archived entries searched); \
                             use `codescout box find \"<title or body fragment>\"`, then `codescout box <box>/<collection> show <entry>`",
                            all.len()
                        ),
                    ));
                }
            }
            // A scratch box (`path_base`) has no other collections to look in.
            return Ok(match path_base {
                None => not_done(json, &found_elsewhere(root, key, &opts.entry, why)),
                Some(_) => not_done(json, &why),
            });
        }
    };
    let node = row.node;
    let file = std::fs::read_to_string(root.join(&node.rel_path))
        .with_context(|| format!("cannot read the entry file {}", node.rel_path))?;
    let (_, body) = frontmatter::parse(&file)
        .with_context(|| format!("the frontmatter of {} does not parse", node.rel_path))?;
    let headings: Vec<String> = parse_all_headings(body)
        .into_iter()
        .map(|h| h.text.trim().to_string())
        .collect();

    const SHORT_BODY_BYTES: usize = 2048;

    // What is shown: the label of the section (`None` for the whole body or no section), its text,
    // and the line that says why there is no text.
    let (section, text, note) = if opts.full {
        (None, body.to_string(), None)
    } else if let Some(wanted) = &opts.section {
        match extract_markdown_section(body, HeadingQuery::new(wanted, Some(1))) {
            Ok(found) => (
                Some(found.heading_text.trim().to_string()),
                found.content.trim_end().to_string(),
                None,
            ),
            Err(_) => {
                return Ok(not_done(
                    json,
                    &format!(
                        "no section {wanted:?} in {}; its headings: {}",
                        node.key,
                        heading_list(&headings)
                    ),
                ))
            }
        }
    } else {
        // The heading the entry has for its Now section, as `entry_section` finds it, is asked of
        // the reader by its raw text and its number among the headings of that text: the reader's
        // exact tier takes it whatever its case or formatting. An entry with no such heading is
        // not asked at all, because the bare name `Now` would reach a heading that merely starts
        // with it (`## Nowhere`).
        let found = entry_section_heading(body, "Now").and_then(|now| {
            let occurrence = parse_all_headings(body)
                .iter()
                .filter(|h| h.text == now.text && h.line <= now.line)
                .count();
            extract_markdown_section(body, HeadingQuery::new(&now.text, Some(occurrence))).ok()
        });
        match found {
            // The section without its heading line, which the label says.
            Some(found) => (
                Some("Now".to_string()),
                found
                    .content
                    .split_once('\n')
                    .map_or("", |(_, rest)| rest)
                    .trim_matches('\n')
                    .trim_end()
                    .to_string(),
                None,
            ),
            None if body.len() <= SHORT_BODY_BYTES && !body.trim().is_empty() => {
                (None, body.to_string(), None)
            }
            None => (
                None,
                String::new(),
                Some(format!(
                    "no Now section; sections: {}  (--section <heading> or --full)",
                    heading_list(&headings)
                )),
            ),
        }
    };

    let status = &node.meta.status;
    let since = node.meta.status_since;
    let kind = &node.meta.entry_kind;
    // The files follow the entry's collection folder: an archived entry stays in its collection
    // folder (`archived:` in its frontmatter), and so do its files.
    let collection_dir = node.rel_path.rsplit_once('/').map_or("", |(d, _)| d);
    let entry_files = super::files::entry_files(root, collection_dir, node.key.as_str());
    let today = chrono::Utc::now().date_naive();
    let mut metadata = json!({"created": node.meta.created, "status_since": since});
    let updated = node
        .meta
        .log
        .iter()
        .filter(|item| {
            matches!(
                item.event,
                LogEvent::Changed { .. } | LogEvent::Edited { .. }
            )
        })
        .map(|item| item.date)
        .max();
    if let Some(updated) = updated {
        metadata["updated"] = json!(updated);
    }
    let confirmed = node
        .meta
        .log
        .iter()
        .filter(|item| matches!(item.event, LogEvent::Confirmed { .. }))
        .map(|item| item.date)
        .max();
    if let Some(date) = confirmed {
        metadata["status_confirmed"] = json!(date);
    }
    let hasher_cell: OnceCell<timeline::load::WorktreeHasher<'_>> = OnceCell::new();
    let get_hasher = || hasher_cell.get_or_init(|| timeline::load::WorktreeHasher::new(root));
    let direct_anchor_reasons = if node.meta.anchors.is_empty() {
        Vec::new()
    } else {
        let hasher = get_hasher();
        anchor_reasons(&node.meta, &|target| hasher.hash(target))
    };
    let changed = direct_anchor_reasons.len();
    if changed > 0 {
        metadata["anchors_changed"] = json!(changed);
    }
    if let Some(when) = &node.meta.revisit_when {
        metadata["revisit_when"] = json!(when);
    }
    let revisit = revisit_date(
        node.meta.revisit_by,
        node.meta.revisit_when.as_deref(),
        node.meta.status_since,
        loaded.node().schema.stale_after_days,
    );
    if let Some(revisit_by) = revisit {
        metadata["revisit_by"] = json!(revisit_by);
        if class_of(&loaded.node().schema, &node.meta)
            .and_then(|class| revisit_due(class, Some(revisit_by), today))
            .is_some()
        {
            metadata["review_overdue"] = json!(true);
        }
    }
    let shown_path = match path_base {
        Some(base) => base.join(&node.rel_path).display().to_string(),
        None => node.rel_path.to_string(),
    };
    let stdout = if json {
        let now = now_section(body);
        let summary = first_sentence(body);
        let sessions = entry_sessions(&node.meta);
        let mut anchors: Vec<String> = node.meta.anchors.iter().map(Anchor::render).collect();
        if path_base.is_some() && anchors.is_empty() {
            anchors = super::scratch::extract_scratch_anchors_and_rels(body).0;
        }
        let bytes = std::fs::metadata(root.join(&node.rel_path))
            .map(|m| m.len() as usize)
            .unwrap_or(body.len());
        let mut value = json!({
            "schema_version": super::READ_SCHEMA_VERSION,
            "shown": true,
            "key": node.key.as_str(),
            "status": status,
            "created": node.meta.created.to_string(),
            "status_since": since.to_string(),
            "metadata": metadata,
            "fields": node.meta.fields,
            "anchors": anchors,
            "kind": kind,
            "title": node.meta.title,
            "path": shown_path,
            "archived": node.archived,
            "bytes": bytes,
            "body": body,
            "now": now,
            "sessions": sessions,
            "created_by": entry_created_by(&node.meta),
            "summary": summary,
            "section": section,
            "text": text,
            "sections": headings,
            "edges": inspect_show_edges(
                root,
                &loaded,
                row,
                &file,
                &direct_anchor_reasons,
                &get_hasher,
                path_base,
            )
            .to_json(),
        });
        // A section was asked for: the count says there are files, the list stays out.
        if !entry_files.is_empty() {
            if opts.section.is_some() && !opts.full {
                value["file_count"] = json!(entry_files.len());
            } else {
                value["files"] = super::files::file_values(collection_dir, &entry_files);
            }
        }
        format!("{value}\n")
    } else {
        let show_edges = if opts.section.is_none() && path_base.is_none() {
            Some(inspect_show_edges(
                root,
                &loaded,
                row,
                &file,
                &direct_anchor_reasons,
                &get_hasher,
                path_base,
            ))
        } else {
            None
        };
        let archived = if node.archived { "  archived" } else { "" };
        let mut out = format!(
            "{}  [{status} since {since}]  {kind}{archived}\n{}\npath: {}\n",
            node.key,
            clipped(&node.meta.title),
            shown_path
        );
        // The status date is already on the first line.
        if let Some(fields) = metadata.as_object_mut() {
            fields.remove("status_since");
        }
        if let Some(line) = crate::memory::metadata::compact(&metadata) {
            out.push_str(&line);
            out.push('\n');
        }
        out.push('\n');
        match note {
            Some(note) => out.push_str(&note),
            None => out.push_str(text.trim_matches('\n')),
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
        // A section was asked for: the count says there are files, the list stays out.
        if opts.section.is_some() && !opts.full {
            if !entry_files.is_empty() {
                out.push_str(&format!("files: {}\n", entry_files.len()));
            }
        } else {
            out.push_str(&super::files::file_lines(collection_dir, &entry_files));
        }
        if let Some(block) = show_edges.as_ref().and_then(ShowEdges::render_text) {
            out.push_str(&block);
        }
        out
    };
    Ok(with_notes(Outcome { code: 0, stdout }, &notes, json))
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ShowEdgeLink {
    rel: String,
    peer: String,
    status: String,
    collection: Option<String>,
    symmetric: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ShowEdges {
    outgoing: Vec<ShowEdgeLink>,
    incoming: Vec<ShowEdgeLink>,
    has_dependencies: bool,
    ready: bool,
    in_cycle: bool,
    unblocks: usize,
    waiting_on: Vec<(String, String)>,
    dependency_abandoned: Vec<(String, String)>,
    conflicts: Vec<(String, String)>,
    suspect: Vec<String>,
    peer_activity: Vec<crate::librarian::kg::overlay::PeerActivityItem>,
}

impl ShowEdges {
    fn to_json(&self) -> Value {
        let link_json = |e: &ShowEdgeLink, key_field: &str| -> Value {
            let mut obj = serde_json::Map::new();
            obj.insert("rel".into(), json!(e.rel));
            obj.insert(key_field.into(), json!(e.peer));
            obj.insert("status".into(), json!(e.status));
            if let Some(coll) = &e.collection {
                obj.insert("collection".into(), json!(coll));
            }
            if e.symmetric {
                obj.insert("symmetric".into(), json!(true));
            }
            Value::Object(obj)
        };
        json!({
            "outgoing": self.outgoing.iter().map(|e| link_json(e, "target")).collect::<Vec<_>>(),
            "incoming": self.incoming.iter().map(|e| link_json(e, "source")).collect::<Vec<_>>(),
            "ready": self.ready,
            "in_cycle": self.in_cycle,
            "waiting_on": self.waiting_on.iter().map(|(k, s)| json!({"key": k, "status": s})).collect::<Vec<_>>(),
            "dependency_abandoned": self.dependency_abandoned.iter().map(|(k, s)| json!({"key": k, "status": s})).collect::<Vec<_>>(),
            "conflicts": self.conflicts.iter().map(|(k, s)| json!({"key": k, "status": s})).collect::<Vec<_>>(),
            "suspect": self.suspect,
            "peer_activity": self.peer_activity,
        })
    }

    fn has_text_block(&self) -> bool {
        !self.outgoing.is_empty()
            || !self.incoming.is_empty()
            || self.in_cycle
            || !self.waiting_on.is_empty()
            || !self.dependency_abandoned.is_empty()
            || !self.conflicts.is_empty()
            || !self.suspect.is_empty()
            || !self.peer_activity.is_empty()
    }

    fn render_text(&self) -> Option<String> {
        if !self.has_text_block() {
            return None;
        }
        let mut out = String::from("\nEdges:\n");
        for e in &self.outgoing {
            let arrow = if e.symmetric { "<->" } else { "->" };
            out.push_str(&format!(
                "  {} {arrow} [[{}]] ({})\n",
                e.rel, e.peer, e.status
            ));
        }
        for e in &self.incoming {
            out.push_str(&format!("  <- {} [[{}]] ({})\n", e.rel, e.peer, e.status));
        }
        if self.in_cycle {
            out.push_str("  dag: cycle\n");
        }
        if self.has_dependencies {
            if !self.dependency_abandoned.is_empty() {
                let list: Vec<String> = self
                    .dependency_abandoned
                    .iter()
                    .map(|(k, s)| format!("[[{k}]] ({s})"))
                    .collect();
                out.push_str(&format!(
                    "  dag: dependency_abandoned {}\n",
                    list.join(", ")
                ));
            } else if !self.waiting_on.is_empty() {
                let list: Vec<String> = self
                    .waiting_on
                    .iter()
                    .map(|(k, s)| format!("[[{k}]] ({s})"))
                    .collect();
                out.push_str(&format!("  dag: waiting_on {}\n", list.join(", ")));
            } else if self.ready {
                if self.unblocks > 0 {
                    out.push_str(&format!("  dag: ready (unblocks {})\n", self.unblocks));
                } else {
                    out.push_str("  dag: ready\n");
                }
            }
        } else if self.ready && self.unblocks > 0 {
            out.push_str(&format!("  dag: ready (unblocks {})\n", self.unblocks));
        }
        for (peer, status) in &self.conflicts {
            out.push_str(&format!("  CONFLICT: [[{peer}]] ({status})\n"));
        }
        for reason in &self.suspect {
            out.push_str(&format!("  SUSPECT: {reason}\n"));
        }
        for peer in &self.peer_activity {
            out.push_str(&format!("  peer_activity: {}\n", peer.render_compact()));
        }
        Some(out)
    }
}

fn display_peer_key_of(
    doc: Option<&crate::librarian::kg::datalog::DocFact>,
    kg_key: &str,
) -> String {
    match doc {
        Some(d) if !d.has_key && d.collection.is_some() => d
            .rel_path
            .rsplit('/')
            .next()
            .and_then(|f| f.strip_suffix(".md"))
            .unwrap_or(d.key.as_str())
            .to_owned(),
        Some(d) => d.key.clone(),
        None => kg_key.to_owned(),
    }
}

fn is_symmetric_show_rel(rel: &str) -> bool {
    matches!(rel, "conflicts_with" | "duplicates" | "relates_to")
}

fn has_own_forward_foundation_rel(
    file_text: &str,
    self_key: &crate::librarian::identity::key::Key,
) -> bool {
    let empty_custom = BTreeSet::new();
    relations_outside_events(file_text).iter().any(|r| {
        local_target(r).is_some_and(|k| k != self_key)
            && classify_relation_label(&r.label, &empty_custom).is_some_and(|res| {
                res.direction == RelationDirection::Forward
                    && matches!(res.canonical_rel.as_str(), "rests_on" | "implements")
            })
    })
}

struct ShowEdgeInputs<'a> {
    entry_kg_key: &'a str,
    docs_by_key: BTreeMap<&'a str, &'a crate::librarian::kg::datalog::DocFact>,
    norm_edges: Vec<(&'a str, &'a str, &'a str)>,
    own_typed_edges: Vec<&'a crate::librarian::kg::datalog::EdgeFact>,
    dag_state: Option<&'a DagItemState>,
    suspect: Vec<String>,
}

fn doc_is_conflict_active(d: &crate::librarian::kg::datalog::DocFact) -> bool {
    let active = d.live || (d.is_judged && !d.archived && timeline::is_in_force_status(&d.status));
    active && !matches!(d.status.as_str(), "proposed" | "draft")
}

fn assemble_show_edges(
    root: &Path,
    schema: &crate::librarian::lifecycle::schema::CollectionSchema,
    row: &Row<'_>,
    inputs: ShowEdgeInputs<'_>,
    overlay_ctx: &crate::librarian::kg::overlay::OverlayContext,
    overlay_claimed: &BTreeSet<String>,
) -> ShowEdges {
    let entry_kg_key = inputs.entry_kg_key;
    let docs_by_key = &inputs.docs_by_key;
    let display_peer_key =
        |kg_key: &str| display_peer_key_of(docs_by_key.get(kg_key).copied(), kg_key);

    let mut outgoing = Vec::new();
    let mut incoming = Vec::new();

    for &(rel, src, dst) in &inputs.norm_edges {
        if rel == "cites" || src == dst {
            continue;
        }
        let sym = is_symmetric_show_rel(rel);
        if src == entry_kg_key {
            let dst_doc = docs_by_key.get(dst).copied();
            outgoing.push(ShowEdgeLink {
                rel: rel.to_owned(),
                peer: display_peer_key(dst),
                status: dst_doc.map_or_else(|| "missing".to_owned(), |d| d.status.clone()),
                collection: dst_doc.and_then(|d| d.collection.clone()),
                symmetric: sym,
            });
        } else if dst == entry_kg_key && !sym {
            let src_doc = docs_by_key.get(src).copied();
            incoming.push(ShowEdgeLink {
                rel: rel.to_owned(),
                peer: display_peer_key(src),
                status: src_doc.map_or_else(|| "missing".to_owned(), |d| d.status.clone()),
                collection: src_doc.and_then(|d| d.collection.clone()),
                symmetric: false,
            });
        }
    }

    // Also include unresolved/missing or cross-repo typed relations written on this entry,
    // routing `RelationDirection::Inverse` (e.g. `**Blocks:** [[missing-task]]` -> `depends_on`
    // inverse) into `incoming` rather than `outgoing`.
    for e in inputs.own_typed_edges {
        if e.dst_key
            .as_deref()
            .is_some_and(|dst| docs_by_key.contains_key(dst))
        {
            continue;
        }
        let rel = e
            .canonical_rel
            .as_deref()
            .or(e.written_rel.as_deref())
            .unwrap_or("relation");
        if rel == "cites" {
            continue;
        }
        let Some(cited) = e.cited_target() else {
            continue;
        };
        let status = if e.target_repo.is_some() || e.resolution_kind == "cross_repo" {
            "cross-repo"
        } else {
            "missing"
        };
        let sym = is_symmetric_show_rel(rel);
        let is_inverse = !sym && e.direction == Some(RelationDirection::Inverse);
        if is_inverse {
            if !incoming.iter().any(|i| i.rel == rel && i.peer == cited) {
                incoming.push(ShowEdgeLink {
                    rel: rel.to_owned(),
                    peer: cited,
                    status: status.to_owned(),
                    collection: None,
                    symmetric: false,
                });
            }
        } else if !outgoing.iter().any(|o| o.rel == rel && o.peer == cited) {
            outgoing.push(ShowEdgeLink {
                rel: rel.to_owned(),
                peer: cited,
                status: status.to_owned(),
                collection: None,
                symmetric: sym,
            });
        }
    }
    outgoing.sort_by(|a, b| a.rel.cmp(&b.rel).then_with(|| a.peer.cmp(&b.peer)));
    incoming.sort_by(|a, b| a.rel.cmp(&b.rel).then_with(|| a.peer.cmp(&b.peer)));

    let mut dummy_breakdown = NonReadyBreakdown::default();
    let ready = classify_row_readiness_with_state(
        schema,
        row,
        inputs.dag_state,
        Some(overlay_claimed),
        &mut dummy_breakdown,
    );
    let has_dependencies = inputs.dag_state.is_some_and(|s| s.has_dependencies);
    let in_cycle = inputs.dag_state.is_some_and(|s| s.in_cycle);
    let unblocks = inputs.dag_state.map_or(0, |s| s.unblocks);
    let status_of = |k: &str| -> String {
        docs_by_key
            .get(k)
            .map_or_else(|| "missing".to_owned(), |d| d.status.clone())
    };
    let mut waiting_on: Vec<(String, String)> = inputs
        .dag_state
        .map(|s| {
            s.waiting_on
                .iter()
                .map(|k| (display_peer_key(k), status_of(k)))
                .chain(
                    s.broken_dependencies
                        .iter()
                        .map(|k| (display_peer_key(k), "missing".to_owned())),
                )
                .collect()
        })
        .unwrap_or_default();
    waiting_on.sort();
    waiting_on.dedup();

    let dependency_abandoned: Vec<(String, String)> = inputs
        .dag_state
        .map(|s| {
            s.dependency_abandoned
                .iter()
                .map(|k| (display_peer_key(k), status_of(k)))
                .collect()
        })
        .unwrap_or_default();

    // Active conflicts matching `datalog::check_active_conflicts` (`a <= b` guard included).
    let mut conflicts: Vec<(String, String)> = Vec::new();
    for &(rel, a_key, b_key) in &inputs.norm_edges {
        if rel != "conflicts_with" || a_key > b_key || a_key == b_key {
            continue;
        }
        let peer_key = if a_key == entry_kg_key {
            b_key
        } else if b_key == entry_kg_key {
            a_key
        } else {
            continue;
        };
        let (Some(a_doc), Some(b_doc)) = (
            docs_by_key.get(a_key).copied(),
            docs_by_key.get(b_key).copied(),
        ) else {
            continue;
        };
        if doc_is_conflict_active(a_doc) && doc_is_conflict_active(b_doc) {
            let disp = display_peer_key(peer_key);
            if !conflicts.iter().any(|(k, _)| k == &disp) {
                conflicts.push((disp, status_of(peer_key)));
            }
        }
    }
    conflicts.sort();

    let my_anchors: Vec<String> = row
        .node
        .meta
        .anchors
        .iter()
        .map(|a| a.target.to_string())
        .collect();
    let empty_rel_targets = BTreeSet::new();
    let peer_activity = crate::librarian::kg::overlay::query_peer_activity_readonly(
        root,
        &crate::librarian::kg::overlay::PeerActivityQuery {
            self_key: row.node.key.as_str(),
            anchors: &my_anchors,
            rel_targets: &empty_rel_targets,
        },
        overlay_ctx,
    );

    ShowEdges {
        outgoing,
        incoming,
        has_dependencies,
        ready,
        in_cycle,
        unblocks,
        waiting_on,
        dependency_abandoned,
        conflicts,
        suspect: inputs.suspect,
        peer_activity,
    }
}

fn inspect_show_edges<'r>(
    root: &'r Path,
    loaded: &LoadedCollection,
    row: &Row<'_>,
    file_text: &str,
    direct_anchor_reasons: &[timeline::Reason],
    get_hasher: &dyn Fn() -> &'r timeline::load::WorktreeHasher<'r>,
    path_base: Option<&Path>,
) -> ShowEdges {
    let schema = &loaded.node().schema;
    let mut dummy_breakdown = NonReadyBreakdown::default();
    if path_base.is_some() {
        return ShowEdges {
            ready: classify_row_readiness(schema, row, None, None, &mut dummy_breakdown),
            ..ShowEdges::default()
        };
    }

    let overlay_ctx = crate::librarian::kg::overlay::OverlayContext::from_env();
    let overlay_claimed =
        crate::librarian::kg::overlay::active_claimed_keys_readonly(root, &overlay_ctx);

    let graph = RepoGraph::new(root);
    if let Some(fast) = inspect_show_edges_from_index(
        &graph,
        loaded,
        row,
        file_text,
        direct_anchor_reasons,
        get_hasher,
        &overlay_ctx,
        &overlay_claimed,
    ) {
        return fast;
    }

    inspect_show_edges_full(
        &graph,
        loaded,
        row,
        get_hasher,
        &overlay_ctx,
        &overlay_claimed,
    )
}

#[allow(clippy::too_many_arguments)]
fn inspect_show_edges_from_index<'r>(
    graph: &RepoGraph,
    loaded: &LoadedCollection,
    row: &Row<'_>,
    file_text: &str,
    direct_anchor_reasons: &[timeline::Reason],
    get_hasher: &dyn Fn() -> &'r timeline::load::WorktreeHasher<'r>,
    overlay_ctx: &crate::librarian::kg::overlay::OverlayContext,
    overlay_claimed: &BTreeSet<String>,
) -> Option<ShowEdges> {
    let root = graph.root();
    let schema = &loaded.node().schema;
    let stem_key = row.node.key.as_str();
    let own_has_forward_foundation = has_own_forward_foundation_rel(file_text, &row.node.key);

    let (snap, should_assess_suspect, needs_foundation_closure, suspect_doc_set): (
        LocalEntrySnapshot,
        bool,
        bool,
        Option<timeline::load::DocSet>,
    ) = graph.read_index(|conn| {
        let snap = load_local_entry_snapshot_from_conn(root, conn, &row.node.rel_path, stem_key)
            .ok()??;
        let has_foundation_edge = snap.local_norm_edges.iter().any(|(rel, src, dst)| {
            src == &snap.entry_kg_key
                && dst != &snap.entry_kg_key
                && matches!(rel.as_str(), "rests_on" | "implements")
        });
        let should_assess_suspect = !row.node.archived
            && (row_is_settled_normative(schema, row)
                || (row.live && (!row.node.meta.anchors.is_empty() || has_foundation_edge)));
        let needs_foundation_closure = should_assess_suspect
            && (has_foundation_edge
                || own_has_forward_foundation
                || snap.has_inverse_foundation_edge);
        let doc_set = if needs_foundation_closure {
            match timeline::load::load_for_entry_from_conn(root, conn, &row.node.rel_path) {
                Ok(set) => Some(set),
                Err(timeline::load::EntryLoadError::Sql(_)) => return None,
                Err(timeline::load::EntryLoadError::Io(_)) => None,
            }
        } else {
            None
        };
        Some((
            snap,
            should_assess_suspect,
            needs_foundation_closure,
            doc_set,
        ))
    })?;

    let suspect = if !should_assess_suspect {
        Vec::new()
    } else if !needs_foundation_closure {
        // No foundation edges: `timeline::assess` depends only on this entry's own anchors,
        // which were already hashed once for `metadata.anchors_changed`.
        direct_anchor_reasons
            .iter()
            .map(ToString::to_string)
            .collect()
    } else if let Some(set) = suspect_doc_set {
        if let Some(doc) = set.docs.get(&row.node.rel_path) {
            let hasher = get_hasher();
            match timeline::assess(&set, doc, &|target| hasher.hash(target)) {
                timeline::State::Suspect(reasons) => {
                    reasons.into_iter().map(|r| r.to_string()).collect()
                }
                _ => Vec::new(),
            }
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let inputs = ShowEdgeInputs {
        entry_kg_key: snap.entry_kg_key.as_str(),
        docs_by_key: snap
            .docs_by_key
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .collect(),
        norm_edges: snap
            .local_norm_edges
            .iter()
            .map(|(r, s, d)| (r.as_str(), s.as_str(), d.as_str()))
            .collect(),
        own_typed_edges: snap.own_typed_edges.iter().collect(),
        dag_state: Some(&snap.dag_state),
        suspect,
    };

    Some(assemble_show_edges(
        root,
        schema,
        row,
        inputs,
        overlay_ctx,
        overlay_claimed,
    ))
}

fn inspect_show_edges_full<'r>(
    graph: &RepoGraph,
    loaded: &LoadedCollection,
    row: &Row<'_>,
    get_hasher: &dyn Fn() -> &'r timeline::load::WorktreeHasher<'r>,
    overlay_ctx: &crate::librarian::kg::overlay::OverlayContext,
    overlay_claimed: &BTreeSet<String>,
) -> ShowEdges {
    let root = graph.root();
    let schema = &loaded.node().schema;
    let (kg, derived, dag) = (graph.input(), graph.derived(), graph.work_dag());
    let docs_by_key: BTreeMap<&str, &crate::librarian::kg::datalog::DocFact> =
        kg.docs.iter().map(|d| (d.key.as_str(), d)).collect();
    let entry_kg_key = kg
        .docs
        .iter()
        .find(|d| d.rel_path == row.node.rel_path)
        .map_or(row.node.key.as_str(), |d| d.key.as_str());

    let has_foundation_edge = derived.norm_edges.iter().any(|(rel, src, dst)| {
        src == entry_kg_key
            && dst != entry_kg_key
            && matches!(rel.as_str(), "rests_on" | "implements")
    });
    let should_assess_suspect = !row.node.archived
        && (row_is_settled_normative(schema, row)
            || (row.live && (!row.node.meta.anchors.is_empty() || has_foundation_edge)));
    let mut suspect: Vec<String> = Vec::new();
    if should_assess_suspect {
        if let Ok(set) = timeline::load::load_for_box(graph, std::slice::from_ref(&loaded.dir)) {
            if let Some(doc) = set.docs.get(&row.node.rel_path) {
                let hasher = get_hasher();
                if let timeline::State::Suspect(reasons) =
                    timeline::assess(&set, doc, &|target| hasher.hash(target))
                {
                    suspect = reasons.into_iter().map(|r| r.to_string()).collect();
                }
            }
        }
    }

    let inputs = ShowEdgeInputs {
        entry_kg_key,
        docs_by_key,
        norm_edges: derived
            .norm_edges
            .iter()
            .filter(|(_, src, dst)| src == entry_kg_key || dst == entry_kg_key)
            .map(|(r, s, d)| (r.as_str(), s.as_str(), d.as_str()))
            .collect(),
        own_typed_edges: kg
            .edges
            .iter()
            .filter(|e| {
                e.src_key == entry_kg_key
                    && matches!(e.origin, EdgeOrigin::BodyRel | EdgeOrigin::FrontmatterRef)
            })
            .collect(),
        dag_state: dag.get_for_path_or_key(&row.node.rel_path, row.node.key.as_str()),
        suspect,
    };

    assemble_show_edges(root, schema, row, inputs, overlay_ctx, overlay_claimed)
}

/// What `show` was asked for.
struct ShowArgs {
    entry: String,
    full: bool,
    section: Option<String>,
}

/// The arguments after `show`, the notes for what was read differently from how it was written, or
/// the refusal when no entry is named. The heading after `--section` is taken as it stands. A word
/// that begins with `--` and is no flag is ignored; of two entries the first is shown, and a
/// `--section` with `--full` shows the section.
fn show_args(args: &[String]) -> Result<(ShowArgs, Vec<String>), String> {
    let usage = usage("show");
    let mut notes = Vec::new();
    let mut entry: Option<String> = None;
    let mut full = false;
    let mut section: Option<String> = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--full" => full = true,
            "--section" => match rest.next() {
                Some(heading) => section = Some(heading.clone()),
                None => notes.push("`--section` had no heading; ignored".to_string()),
            },
            other => {
                if let Some(heading) = other.strip_prefix("--section=") {
                    section = Some(heading.to_string());
                } else if other.starts_with("--") {
                    notes.push(format!(
                        "ignored {}: `show` takes --full and --section H",
                        clipped(other)
                    ));
                } else if entry.is_some() {
                    notes.push(format!(
                        "`show` shows one entry; ignored {}, ask for it in its own call",
                        clipped(other)
                    ));
                } else {
                    entry = Some(other.to_string());
                }
            }
        }
    }
    if full && section.is_some() {
        notes.push("`--full` ignored: `--section` shows one section".to_string());
        full = false;
    }
    match entry {
        Some(entry) => Ok((
            ShowArgs {
                entry,
                full,
                section,
            },
            notes,
        )),
        None => Err(format!("name an entry to show; usage: {usage}")),
    }
}

/// `headings` on one line, the first [`HEADING_LIST`] of them; `none` for an entry without one.
fn heading_list(headings: &[String]) -> String {
    if headings.is_empty() {
        return "none".to_string();
    }
    let shown: Vec<String> = headings
        .iter()
        .take(HEADING_LIST)
        .map(|h| clipped(h))
        .collect();
    match headings.len().saturating_sub(HEADING_LIST) {
        0 => shown.join(", "),
        more => format!("{}, and {more} more", shown.join(", ")),
    }
}
/// What `find` was asked for.
#[derive(Default)]
struct FindArgs {
    text: String,
    all: bool,
    /// Search only the entries whose `tags` hold this word.
    tag: Option<String>,
    /// Search only the entries of these kinds (`--kind a,b`).
    kind: Vec<String>,
    /// Search only the entries of this status; a box reads the word as `list --status` does.
    status: Option<String>,
    /// The entries to find hold every word of `text`, each in any place of the title or the body,
    /// and not `text` as one text: the second reading of a text of several words
    /// ([`read_by_word`]).
    every_word: bool,
}

/// The arguments after `find`, and the notes for what was read differently from how it was written.
/// `--all` and `--tag T` are the flags, and every other argument is the text, joined with one
/// space. `--limit` (with the number after it) and `--limit=N` belong to `--meaning`: a text search
/// lists every entry that holds the text, so they are ignored and the text is searched. The refusal
/// is the text that is empty or only white space: there is nothing to look for. A text that begins
/// with `--` and is no flag is searched as text.
fn find_args(args: &[String]) -> Result<(FindArgs, Vec<String>), String> {
    let mut notes = Vec::new();
    let mut all = false;
    let mut tag = None;
    let mut kind: Vec<String> = Vec::new();
    let mut status = None;
    let mut words: Vec<&str> = Vec::new();
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--all" => all = true,
            "--tag" => set_tag(&mut tag, rest.next().map(String::as_str), &mut notes),
            "--kind" => set_kind(&mut kind, rest.next().map(String::as_str), &mut notes),
            "--status" => set_status(&mut status, rest.next().map(String::as_str), &mut notes),
            "--limit" => {
                let value = rest.next_if(|v| v.parse::<usize>().is_ok());
                notes.push(format!(
                    "ignored --limit{}: a text search lists every entry that holds the text; \
                     `--limit` belongs to `--meaning`",
                    value.map_or_else(String::new, |v| format!(" {v}"))
                ));
            }
            other => match (
                other.strip_prefix("--tag="),
                other.strip_prefix("--kind="),
                other.strip_prefix("--status="),
            ) {
                (Some(word), _, _) => set_tag(&mut tag, Some(word), &mut notes),
                (_, Some(word), _) => set_kind(&mut kind, Some(word), &mut notes),
                (_, _, Some(word)) => set_status(&mut status, Some(word), &mut notes),
                _ if other.starts_with("--limit=") => notes.push(format!(
                    "ignored {}: a text search lists every entry that holds the text; `--limit` \
                     belongs to `--meaning`",
                    clipped(other)
                )),
                _ => words.push(other),
            },
        }
    }
    let text = words.join(" ");
    if text.trim().is_empty() {
        // A filter with no text is a search by filter: every entry that matches it, with no line to
        // show.
        if tag.is_none() && kind.is_empty() && status.is_none() {
            return Err(format!(
                "`find` needs a text to look for; usage: {}",
                usage("find")
            ));
        }
        notes.push(if kind.is_empty() && status.is_none() {
            "no text given: every entry that carries the tag is listed".to_string()
        } else {
            "no text given: every entry that matches the filter is listed".to_string()
        });
    }
    Ok((
        FindArgs {
            text,
            all,
            tag,
            kind,
            status,
            every_word: false,
        },
        notes,
    ))
}

/// Reads `opts` by word and notes it: what a text of two or more words is searched as when no
/// entry searched holds it as one text, which is the first reading and stays the answer when an
/// entry holds it. `false`, with nothing changed, for a text of one word (it has no second
/// reading) and for `opts` already read by word. The decision "a box verb does what the agent
/// meant" (adr box) is why several words that no entry holds as one text are not a bare zero.
fn read_by_word(opts: &mut FindArgs, notes: &mut Vec<String>) -> bool {
    if opts.every_word || opts.text.split_whitespace().nth(1).is_none() {
        return false;
    }
    opts.every_word = true;
    notes.push(format!(
        "no entry searched holds \"{}\" as one text; searched for the entries that hold every \
         word of it",
        clipped(&opts.text)
    ));
    true
}

/// What the scope line says the entries do: `hold "<text>"` (`hold every word of "<text>"` when the
/// text is read by word), or, when the call gave filters and no text, `carry the tag` (a tag alone)
/// or `match the filter`.
fn held(opts: &FindArgs) -> String {
    if opts.every_word {
        format!("hold every word of \"{}\"", clipped(&opts.text))
    } else if !opts.text.trim().is_empty() {
        format!("hold \"{}\"", clipped(&opts.text))
    } else if opts.kind.is_empty() && opts.status.is_none() {
        "carry the tag".to_string()
    } else {
        "match the filter".to_string()
    }
}

/// The first line of `body` that holds one of `variants` (already lowercase, compared with the line in
/// lowercase), with its 1-based number in `file`, of which `body` is the end: the lines of the
/// frontmatter count. The line is trimmed. An empty `variants` slice is a search by tag alone: no line.
fn first_matching_line(file: &str, body: &str, variants: &[String]) -> Option<(usize, String)> {
    if variants.is_empty() {
        return None;
    }
    let before = file[..file.len() - body.len()].matches('\n').count();
    body.lines()
        .enumerate()
        .find(|(_, line)| contains_phrase_or_compound(&line.to_lowercase(), variants))
        .map(|(i, line)| (before + i + 1, line.trim().to_string()))
}

/// The line of `body` that holds the most of `words` (already lowercase; the first line of several
/// that hold as many), numbered and trimmed as [`first_matching_line`] gives a line. `None` when no
/// line holds a word: the title holds them all.
fn line_with_most_words(file: &str, body: &str, words: &[&str]) -> Option<(usize, String)> {
    let before = file[..file.len() - body.len()].matches('\n').count();
    let mut best: Option<(usize, usize, &str)> = None;
    for (i, line) in body.lines().enumerate() {
        let lower = line.to_lowercase();
        let held = words.iter().filter(|word| lower.contains(**word)).count();
        if held > best.map_or(0, |(most, ..)| most) {
            best = Some((held, i, line));
        }
    }
    best.map(|(_, i, line)| (before + i + 1, line.trim().to_string()))
}

/// `find` over the loaded box `key`: the entries searched, as [`find`] says, ranked by relevance,
/// normative standing, and 1-hop KG citation authority (falling back to [`rows`] order on ties). An
/// entry file that cannot be read, is not UTF-8 or has no frontmatter that parses has
/// no body hit, and is counted in the scope line: so is an entry file that the load could not read
/// (`loaded.unread`), which is also named, with its reason, on a line of its own. An unread file
/// is counted as not read whatever its liveness: an archived or terminal one is counted without
/// `--all`, because its liveness is unknown. The number beside the answer is the count of the
/// entries found, which tells the caller whether the text has its second reading to try
/// ([`read_by_word`]).
fn find_in(
    root: &Path,
    key: &str,
    loaded: &LoadedCollection,
    opts: &FindArgs,
    json: bool,
) -> (Outcome, usize) {
    find_in_ranked(root, key, loaded, opts, json, true)
}

fn find_in_ranked(
    root: &Path,
    key: &str,
    loaded: &LoadedCollection,
    opts: &FindArgs,
    json: bool,
    rank_hits: bool,
) -> (Outcome, usize) {
    let all = rows(loaded);
    // A literal, case-insensitive substring (plus contiguous `-`/`_` compound join for purely
    // alphanumeric multi-word queries such as `"sqlite vec"` <-> `"sqlite-vec"`).
    let needle = opts.text.to_lowercase();
    let variants = phrase_variants(&needle);
    // Read by word, each word is such a substring, and an entry holds them all in any place.
    let words: Vec<&str> = if opts.every_word {
        let mut words: Vec<&str> = needle.split_whitespace().collect();
        words.sort_unstable();
        words.dedup();
        words
    } else {
        Vec::new()
    };
    // The status word is read against this box's statuses, as `list --status` reads it; a box that
    // does not declare it holds no entry of that status.
    let status = opts
        .status
        .as_deref()
        .map(|word| resolve_status(loaded.node().schema.statuses.keys(), word).map(str::to_string));
    // With `--tag`, `--kind` or `--status`, an entry of another tag, kind or status is neither
    // searched nor left out: `--all` would not add it. A status asked for by name reaches the
    // terminal entries, as in `list`.
    let (searched, left_out): (Vec<&Row<'_>>, Vec<&Row<'_>>) = all
        .iter()
        .filter(|row| has_tag(row, opts.tag.as_deref()))
        .filter(|row| has_kind(row, &opts.kind))
        .filter(|row| match &status {
            None => true,
            Some(declared) => declared.as_deref() == Some(row.node.meta.status.as_str()),
        })
        .partition(|row| {
            opts.all
                || if status.is_some() {
                    !row.node.archived
                } else {
                    row.live
                }
        });
    // A row that is left out and not archived is terminal.
    let not_terminal = left_out.iter().filter(|row| !row.node.archived).count();
    let not_archived = left_out.len() - not_terminal;

    // The files that the lenient load did not read are not searched; they count as not read with
    // the files that cannot be read now.
    let mut not_read = loaded.not_read().len();
    struct RawFindHit<'a> {
        row: &'a Row<'a>,
        line: Option<(usize, String)>,
        body: String,
    }
    let mut raw_hits: Vec<RawFindHit<'_>> = Vec::new();
    for row in &searched {
        let file = std::fs::read_to_string(root.join(&row.node.rel_path)).ok();
        let read = file
            .as_deref()
            .and_then(|file| Some((file, frontmatter::parse(file).ok()?.1)));
        if read.is_none() {
            not_read += 1;
        }
        let title = row.node.meta.title.to_lowercase();
        let (found, line) = if words.is_empty() {
            if variants.is_empty() {
                (true, None)
            } else {
                let line = read.and_then(|(file, body)| first_matching_line(file, body, &variants));
                (
                    line.is_some() || contains_phrase_or_compound(&title, &variants),
                    line,
                )
            }
        } else {
            let body = read
                .map(|(_, body)| body.to_lowercase())
                .unwrap_or_default();
            let found = words
                .iter()
                .all(|word| title.contains(*word) || body.contains(*word));
            let line = read
                .filter(|_| found)
                .and_then(|(file, body)| line_with_most_words(file, body, &words));
            (found, line)
        };
        if found {
            let body = read.map_or_else(String::new, |(_, b)| b.to_owned());
            raw_hits.push(RawFindHit { row, line, body });
        }
    }

    let hits: Vec<(&Row<'_>, Option<(usize, String)>)> =
        if rank_hits && raw_hits.len() > 1 && !opts.text.trim().is_empty() {
            let authority = FindAuthorityIndex::load(root);
            let inputs: Vec<LexicalHitInput<'_>> = raw_hits
                .iter()
                .map(|h| LexicalHitInput {
                    key: h.row.node.key.as_str(),
                    rel_path: &h.row.node.rel_path,
                    title: &h.row.node.meta.title,
                    body: &h.body,
                    matched_line: h.line.as_ref().map(|(_, t)| t.as_str()),
                    kind: &h.row.node.meta.entry_kind,
                    status: &h.row.node.meta.status,
                    is_live: Some(h.row.live),
                })
                .collect();
            let order = rank_lexical_hits(root, &authority, &opts.text, &inputs);
            order
                .into_iter()
                .map(|i| {
                    let h = &raw_hits[i];
                    (h.row, h.line.clone())
                })
                .collect()
        } else {
            raw_hits.into_iter().map(|h| (h.row, h.line)).collect()
        };
    let found = hits.len();

    let stdout = if json {
        let hits: Vec<_> = hits
            .iter()
            .map(|(row, line)| {
                json!({
                    "key": row.node.key.as_str(),
                    "status": row.node.meta.status,
                    "title": row.node.meta.title,
                    "kind": row.node.meta.entry_kind,
                    "tags": row.node.meta.tags,
                    "path": row.node.rel_path,
                    "line": line.as_ref().map(|(n, _)| n),
                    "match": line.as_ref().map_or(row.node.meta.title.as_str(), |(_, text)| text.as_str()),
                })
            })
            .collect();
        let value = json!({
            "shown": true,
            "key": key,
            "text": opts.text,
            "tag": opts.tag,
            "kind": opts.kind,
            "status": opts.status,
            "hits": hits,
            "searched": searched.len(),
            "not_searched": {"terminal": not_terminal, "archived": not_archived},
            "not_read": not_read,
            "unparsed": unparsed_only(loaded),
            "unread": unread_json(loaded.not_read()),
        });
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for (row, line) in &hits {
            text.push_str(&format!(
                "{}  {}  {}\n",
                row.node.key,
                row.node.meta.status,
                clipped(&row.node.meta.title)
            ));
            if let Some((n, line)) = line {
                text.push_str(&format!("  L{n}: {}\n", clipped_to(line, MATCH_CLIP)));
            }
        }
        for file in loaded.not_read() {
            text.push_str(&format!("not read: {}\n", unread_line(file)));
        }
        // The scope: what was searched, what was left out and the flag that adds it.
        let mut scope = vec!["title and body".to_string()];
        if let Some(tag) = &opts.tag {
            scope.push(format!("tag {tag}"));
            if searched.is_empty() && left_out.is_empty() {
                scope.push(format!("no entry has the tag; {}", tags_in_use(&all)));
            }
        }
        if !opts.kind.is_empty() {
            scope.push(format!("kind {}", opts.kind.join(" or ")));
        }
        if let Some(word) = &opts.status {
            scope.push(format!("status {word}"));
        }
        if not_read > 0 {
            let files = if not_read == 1 { "file" } else { "files" };
            scope.push(format!("{not_read} {files} not read"));
        }
        match unparsed_only(loaded).len() {
            0 => {}
            1 => scope.push(format!(
                "1 file does not parse: {} {key} check",
                super::box_command()
            )),
            n => scope.push(format!(
                "{n} files do not parse: {} {key} check",
                super::box_command()
            )),
        }
        let which = if opts.all {
            scope.push("live, terminal and archived searched".to_string());
            "entries"
        } else {
            scope.push(format!(
                "{not_terminal} terminal and {not_archived} archived not searched: --all"
            ));
            "live entries"
        };
        text.push_str(&format!(
            "{} of {} {which} of {key} {} ({})\n",
            hits.len(),
            searched.len(),
            held(opts),
            scope.join("; ")
        ));
        text
    };
    (Outcome { code: 0, stdout }, found)
}

/// `find`: the entries of the box `key` whose title or body holds the text, as a literal,
/// case-insensitive substring. A text of several words that no entry searched holds is read by
/// word ([`read_by_word`]): the entries that hold every word, with a note. One line per entry (`<key>  <status>  <title>`), then
/// `  L<n>: <the first matching line>` when the match is in the body (`n` counts the lines of the
/// entry file). The scope is the last line of the answer: how many of how many entries were searched,
/// what was left out and the flag that adds it; `note:` lines, when the call was read differently
/// from how it was written, follow it. No hit is exit 0.
pub fn find(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    // A semantic query goes through the async door of `run`; this path reads the folder only.
    if asks_for_meaning(&args) {
        return Ok(not_done(
            json,
            "`--meaning` asks the semantic index through the `doc` door, which runs in `run`, \
             not in `evaluate`: nothing is searched here",
        ));
    }
    let (mut opts, mut notes) = match find_args(&args) {
        Ok(parsed) => parsed,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let loaded = load_collection_lenient(root, key)?;
    let (mut out, found) = find_in(root, key, &loaded, &opts, json);
    if found == 0 && read_by_word(&mut opts, &mut notes) {
        out = find_in(root, key, &loaded, &opts, json).0;
    }
    Ok(with_notes(out, &notes, json))
}
/// `find` without a box key: the live entries of every live box whose title or body holds the text,
/// as [`find`] reads one box. A hit line is `<box>  <entry key>  <status>  <title>`, then
/// `  L<n>: <the first matching line>` when the match is in the body. A box that cannot be loaded
/// does not stop the search: it is named, with its reason, as `not searched:` and in the scope line,
/// which is always the last line and says how many entries of how many boxes were searched, what
/// `--all` adds and which entry files do not parse (per box, with the count). A text of several
/// words that no entry of any box holds is read by word ([`read_by_word`]), for every box alike. In `--json`,
/// `unparsed` lists those paths for every box, as single-box `find` and `list` do, `unparsed_count`
/// counts them and `unparsed_boxes` groups them by box. `--meaning` asks the
/// semantic index, which only [`find_many_by_meaning`] reaches (the async path); here it is refused.
/// No hit is exit 0.
pub fn find_all(root: &Path, args: &[String], json: bool) -> Result<Outcome> {
    find_over(root, collection_targets(root), None, args, json)
}

/// `find` on the key of a box of several collections: the search of [`find_all`] over the
/// collections of that box, each hit naming its collection's address.
pub(super) fn find_in_box(
    root: &Path,
    key: &str,
    collections: &[Address],
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let targets = collections
        .iter()
        .map(|a| (a.to_string(), a.clone()))
        .collect();
    find_over(root, targets, Some(key), args, json)
}

/// What one pass of [`find_over`] over its collections gathered.
#[derive(Default)]
struct Swept {
    hits: Vec<serde_json::Value>,
    /// `(box, line)` of each file a loaded box could not read.
    unread: Vec<(String, String)>,
    unread_all: Vec<serde_json::Value>,
    not_searched: Vec<(String, String)>,
    /// `(box, unparsed files)` of each box with an entry file that does not parse.
    unparsed: Vec<(String, Vec<String>)>,
    boxes: usize,
    searched: usize,
    terminal: usize,
    archived: usize,
    not_read: usize,
}

/// One pass of [`find_over`]: [`find_in`] for `opts` in each collection of `targets`, summed.
fn sweep(root: &Path, targets: &[(String, Address)], opts: &FindArgs) -> Result<Swept> {
    let count = |v: &serde_json::Value, path: &str| -> usize {
        v.pointer(path)
            .and_then(serde_json::Value::as_u64)
            .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX))
    };
    let mut swept = Swept::default();
    for (key, address) in targets {
        let loaded = match load_collection_lenient(root, &address.to_string()) {
            Ok(loaded) => loaded,
            Err(e) if e.is_missing() => continue,
            Err(e) => {
                swept
                    .not_searched
                    .push((key.clone(), clipped_to(&one_line(&anyhow!(e)), REASON_CLIP)));
                continue;
            }
        };
        let one: serde_json::Value = serde_json::from_str(
            &find_in_ranked(root, key, &loaded, opts, true, false)
                .0
                .stdout,
        )?;
        swept.boxes += 1;
        swept.searched += count(&one, "/searched");
        swept.terminal += count(&one, "/not_searched/terminal");
        swept.archived += count(&one, "/not_searched/archived");
        swept.not_read += count(&one, "/not_read");
        let files: Vec<String> = one["unparsed"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if !files.is_empty() {
            swept.unparsed.push((key.clone(), files));
        }
        for mut hit in one["hits"].as_array().cloned().unwrap_or_default() {
            hit["box"] = json!(key);
            swept.hits.push(hit);
        }
        for file in loaded.not_read() {
            swept.unread.push((key.clone(), unread_line(file)));
        }
        swept
            .unread_all
            .extend(unread_json(loaded.not_read()).into_iter().map(|mut u| {
                u["box"] = json!(key);
                u
            }));
    }

    // Rerank hits globally across all searched collections by lexical relevance, optional local
    // `sqlite-vec` coherence, normative standing (`in_force` ADRs/laws > noisy telemetry logs),
    // and 1-hop KG citation authority (§ 8.1.2, § 10 Slice 3).
    if swept.hits.len() > 1 && !opts.text.trim().is_empty() {
        let authority = FindAuthorityIndex::load(root);
        let bodies: Vec<String> = swept
            .hits
            .iter()
            .map(|hit| {
                let rel = hit["path"].as_str().unwrap_or_default();
                std::fs::read_to_string(root.join(rel))
                    .ok()
                    .and_then(|raw| frontmatter::parse(&raw).ok().map(|(_, b)| b.to_owned()))
                    .unwrap_or_default()
            })
            .collect();
        let inputs: Vec<LexicalHitInput<'_>> = swept
            .hits
            .iter()
            .zip(bodies.iter())
            .map(|(hit, body)| LexicalHitInput {
                key: hit["key"].as_str().unwrap_or_default(),
                rel_path: hit["path"].as_str().unwrap_or_default(),
                title: hit["title"].as_str().unwrap_or_default(),
                body,
                matched_line: hit["line"].as_u64().and_then(|_| hit["match"].as_str()),
                kind: hit["kind"].as_str().unwrap_or_default(),
                status: hit["status"].as_str().unwrap_or_default(),
                is_live: None,
            })
            .collect();
        let order = rank_lexical_hits(root, &authority, &opts.text, &inputs);
        let old = std::mem::take(&mut swept.hits);
        let mut by_idx: Vec<Option<serde_json::Value>> = old.into_iter().map(Some).collect();
        swept.hits = order.into_iter().filter_map(|i| by_idx[i].take()).collect();
    }

    Ok(swept)
}

/// The search of [`find_all`] over `targets` (the name each hit carries, and the collection): every
/// live collection, or, `in_box`, the collections of that box.
fn find_over(
    root: &Path,
    targets: Vec<(String, Address)>,
    in_box: Option<&str>,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    if asks_for_meaning(&args) {
        return Ok(not_done(
            json,
            "`--meaning` asks the semantic index, which runs in `run` and not in `evaluate`: \
             nothing is searched here",
        ));
    }
    let (mut opts, mut notes) = match find_args(&args) {
        Ok(parsed) => parsed,
        Err(why) => return Ok(not_done(json, &why)),
    };
    // The two readings of a text are of the whole search, so one answer never mixes their hits.
    let mut swept = sweep(root, &targets, &opts)?;
    if swept.hits.is_empty() && read_by_word(&mut opts, &mut notes) {
        swept = sweep(root, &targets, &opts)?;
    }
    let Swept {
        hits,
        unread,
        unread_all,
        not_searched,
        unparsed,
        boxes,
        searched,
        terminal,
        archived,
        not_read,
    } = swept;
    let unparsed_total: usize = unparsed.iter().map(|(_, files)| files.len()).sum();
    let stdout = if json {
        let value = json!({
            "shown": true,
            "text": opts.text,
            "tag": opts.tag,
            "kind": opts.kind,
            "status": opts.status,
            "hits": hits,
            "boxes_searched": boxes,
            "searched": searched,
            "not_searched": {"terminal": terminal, "archived": archived},
            "not_searched_boxes": not_searched.iter()
                .map(|(key, reason)| json!({"key": key, "reason": reason}))
                .collect::<Vec<_>>(),
            "not_read": not_read,
            "unparsed": unparsed.iter()
                .flat_map(|(_, files)| files.iter())
                .collect::<Vec<_>>(),
            "unparsed_count": unparsed_total,
            "unparsed_boxes": unparsed.iter()
                .map(|(key, files)| json!({"key": key, "count": files.len(), "files": files}))
                .collect::<Vec<_>>(),
            "unread": unread_all,
        });
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for hit in &hits {
            // An agent that asks by kind sees the kind of each hit; the other searches keep the line.
            let kind = if opts.kind.is_empty() {
                String::new()
            } else {
                format!("{}  ", hit["kind"].as_str().unwrap_or_default())
            };
            text.push_str(&format!(
                "{}  {}  {kind}{}  {}\n",
                hit["box"].as_str().unwrap_or_default(),
                hit["key"].as_str().unwrap_or_default(),
                hit["status"].as_str().unwrap_or_default(),
                clipped(hit["title"].as_str().unwrap_or_default())
            ));
            if let Some(n) = hit["line"].as_u64() {
                text.push_str(&format!(
                    "  L{n}: {}\n",
                    clipped_to(hit["match"].as_str().unwrap_or_default(), MATCH_CLIP)
                ));
            }
        }
        for (key, line) in &unread {
            text.push_str(&format!("not read: {key}: {line}\n"));
        }
        for (key, reason) in &not_searched {
            text.push_str(&format!("not searched: {key}: {reason}\n"));
        }
        let mut scope = vec!["title and body".to_string()];
        if let Some(tag) = &opts.tag {
            scope.push(format!("tag {tag}"));
        }
        if !opts.kind.is_empty() {
            scope.push(format!("kind {}", opts.kind.join(" or ")));
        }
        if let Some(word) = &opts.status {
            scope.push(format!("status {word}"));
        }
        if not_read > 0 {
            let files = if not_read == 1 { "file" } else { "files" };
            scope.push(format!("{not_read} {files} not read"));
        }
        match unparsed_total {
            0 => {}
            n => {
                let which: Vec<String> = unparsed
                    .iter()
                    .map(|(key, files)| format!("{key} ({})", files.len()))
                    .collect();
                let verb = if n == 1 {
                    "file does not parse"
                } else {
                    "files do not parse"
                };
                scope.push(format!(
                    "{n} {verb}: {}; {} <key> check",
                    which.join(", "),
                    super::box_command()
                ));
            }
        }
        let which = if opts.all {
            scope.push("live, terminal and archived searched".to_string());
            "entries"
        } else {
            scope.push(format!(
                "{terminal} terminal and {archived} archived not searched: --all"
            ));
            "live entries"
        };
        match not_searched.len() {
            0 => {}
            n => {
                let names: Vec<&str> = not_searched.iter().map(|(k, _)| k.as_str()).collect();
                let word = if n == 1 { "box" } else { "boxes" };
                scope.push(format!("{n} {word} not searched: {}", names.join(", ")));
            }
        }
        let over = match in_box {
            Some(key) => format!(
                "{boxes} {} of box {key}",
                if boxes == 1 {
                    "collection"
                } else {
                    "collections"
                }
            ),
            None => format!("{boxes} {}", if boxes == 1 { "box" } else { "boxes" }),
        };
        text.push_str(&format!(
            "{} of {searched} {which} of {over} {} ({})\n",
            hits.len(),
            held(&opts),
            scope.join("; ")
        ));
        text
    };
    Ok(with_notes(Outcome { code: 0, stdout }, &notes, json))
}

/// The entries a `find --meaning` shows when `--limit` is not given: the number `memory(read, box,
/// query)` shows too.
const MEANING_SHOWN: usize = 5;

/// What `find --meaning` was asked for.
struct MeaningArgs {
    query: String,
    limit: usize,
}

/// Whether the `find` arguments ask the semantic index: `--meaning` is among them.
pub(super) fn asks_for_meaning(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == "--meaning" || a.starts_with("--meaning="))
}

/// The arguments of `find` when `--meaning` is among them (`None`: it is not, and `find_args`
/// reads them as the text to look for), and the notes for what was read differently from how it
/// was written. The query is the argument after `--meaning` (even one that begins with `--`), the
/// value of `--meaning=Q`, and every argument that is no flag: they are joined with one space, as
/// the words of a text search are. `--limit N` (default [`MEANING_SHOWN`]) is the most entries
/// shown; a `--limit` that is not a whole number of at least 1 shows the default, and the last of
/// two wins. `--all` and `--tag` have nothing to add to a search by meaning (archived entries are
/// not searched and closed ones always are), so they are ignored. The refusal is a query that is
/// empty: there is nothing to rank.
fn meaning_args(args: &[String]) -> Result<Option<(MeaningArgs, Vec<String>)>, String> {
    if !asks_for_meaning(args) {
        return Ok(None);
    }
    let is_flag = |a: &str| {
        matches!(
            a,
            "--limit" | "--all" | "--tag" | "--kind" | "--status" | "--meaning"
        ) || a.starts_with("--limit=")
            || a.starts_with("--tag=")
            || a.starts_with("--kind=")
            || a.starts_with("--status=")
            || a.starts_with("--meaning=")
    };
    let mut notes = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut limit: Option<usize> = None;
    let mut asked = 0usize;
    let mut set_limit = |value: Option<&str>, notes: &mut Vec<String>| {
        let parsed = value
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|n| *n >= 1);
        match parsed {
            Some(n) => {
                if limit.replace(n).is_some() {
                    notes.push(format!("`--limit` was given twice; used the last, {n}"));
                }
            }
            None => notes.push(format!(
                "`--limit` takes a whole number of at least 1 (got {}); showing {MEANING_SHOWN}",
                value.map_or_else(|| "nothing".to_string(), clipped)
            )),
        }
    };
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--meaning" => {
                asked += 1;
                if let Some(value) = rest.next_if(|v| !is_flag(v)) {
                    words.push(value.clone());
                }
            }
            "--limit" => {
                let value = rest.next_if(|v| !is_flag(v));
                set_limit(value.map(String::as_str), &mut notes);
            }
            "--all" => notes.push(
                "ignored --all: archived entries are not searched by meaning and closed ones \
                 always are"
                    .to_string(),
            ),
            "--tag" | "--kind" | "--status" => {
                let value = rest.next_if(|v| !is_flag(v));
                notes.push(format!(
                    "ignored {arg}{}: a search by meaning does not filter by tag, kind or status",
                    value.map_or_else(String::new, |v| format!(" {}", clipped(v)))
                ));
            }
            other => {
                if let Some(query) = other.strip_prefix("--meaning=") {
                    asked += 1;
                    notes.push(format!(
                        "read {} as --meaning {}",
                        clipped(other),
                        clipped(query)
                    ));
                    words.push(query.to_string());
                } else if let Some(value) = other.strip_prefix("--limit=") {
                    set_limit(Some(value), &mut notes);
                } else if other.starts_with("--tag=")
                    || other.starts_with("--kind=")
                    || other.starts_with("--status=")
                {
                    notes.push(format!(
                        "ignored {}: a search by meaning does not filter by tag, kind or status",
                        clipped(other)
                    ));
                } else {
                    words.push(other.to_string());
                }
            }
        }
    }
    if asked > 1 {
        notes.push("`--meaning` was given more than once; the queries are joined".to_string());
    }
    let query = words.join(" ");
    if query.trim().is_empty() {
        return Err(format!(
            "`--meaning` needs a query to rank the entries by: --meaning \"<query>\"; usage: {}",
            usage("find")
        ));
    }
    Ok(Some((
        MeaningArgs {
            query,
            limit: limit.unwrap_or(MEANING_SHOWN),
        },
        notes,
    )))
}

/// `find` of the box `key`, asked in the project folder `root`, through `door`: the folder path of
/// [`find`] without `--meaning`, which never calls the door, and with it the entries the semantic
/// index ranks ([`find_meaning`]). `door` is on the checkout [`main_folder`] names, or `root`.
pub async fn find_through(
    door: &dyn DocDoor,
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    match meaning_args(&args) {
        Ok(None) => find(root, key, &args, json),
        Ok(Some((opts, notes))) => find_meaning(door, root, key, &opts, notes, json).await,
        Err(why) => Ok(not_done(json, &why)),
    }
}

/// The project folder `root` of a linked git worktree ([`linked_worktree`], the check the box writes
/// ask) in its main checkout, or `None` for any other root. The semantic index covers the main
/// checkout and never a worktree, so a `--meaning` query asked in a worktree runs there.
fn main_folder(root: &Path) -> Option<PathBuf> {
    let wt = linked_worktree(root)?;
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    Some(match root.strip_prefix(&wt.checkout) {
        Ok(rel) if !rel.as_os_str().is_empty() => wt.main.join(rel),
        _ => wt.main,
    })
}

/// The librarian context a `--meaning` query asked in `root` runs on: the one of the main checkout
/// ([`main_folder`]) for a linked worktree, else the one of `root`.
async fn index_context(root: &Path) -> Result<crate::librarian::tools::ToolContext> {
    match main_folder(root) {
        Some(main) if !main.is_dir() => anyhow::bail!("there is no such folder"),
        Some(main) => super::write::context_of(&main).await,
        None => super::write::context_of(root).await,
    }
}

/// Whose files an answer names: the project folder `root`, which is `elsewhere` when the call was
/// not made in it (the main checkout, for a query of a linked worktree).
struct Place<'a> {
    root: &'a Path,
    elsewhere: bool,
}

impl Place<'_> {
    /// A repo-relative path as the answer shows it: absolute when it is `elsewhere`, so nobody
    /// reads it as a file of the folder the call was made in.
    fn shown(&self, rel: &str) -> String {
        if self.elsewhere && !rel.is_empty() {
            crate::util::fs::to_forward_slash(&self.root.join(rel))
        } else {
            rel.to_string()
        }
    }

    /// The `unparsed` paths of the box query answer `answer`, as the answer shows them.
    fn unparsed(&self, answer: &Value) -> Vec<Value> {
        let files = answer["unparsed"].as_array().map_or(&[][..], Vec::as_slice);
        files
            .iter()
            .map(|f| {
                f.as_str()
                    .map_or_else(|| f.clone(), |rel| json!(self.shown(rel)))
            })
            .collect()
    }

    /// The `unread` files of the box query answer `answer`, as the answer shows them.
    fn unread(&self, answer: &Value) -> Vec<Value> {
        let mut files = answer["unread"].as_array().cloned().unwrap_or_default();
        for file in &mut files {
            if let Some(shown) = file["path"].as_str().map(|rel| self.shown(rel)) {
                file["path"] = json!(shown);
            }
        }
        files
    }

    /// Gives each hit the path the answer shows.
    fn show_hits(&self, hits: &mut [Value]) {
        for hit in hits {
            let shown = self.shown(hit["path"].as_str().unwrap_or_default());
            hit["path"] = json!(shown);
        }
    }
}

/// The note of an answer the index of the main checkout `main` gave to a query of a linked worktree.
fn main_checkout_note(main: &Path) -> String {
    format!(
        "the hits and the index state come from the main checkout {}; entries that only this \
         worktree holds are not among them",
        crate::util::fs::to_forward_slash(main)
    )
}

/// The note of a `--meaning` query asked in `root` that no semantic index answered: `step` says what
/// failed (`could not start`, `did not run`) and `why` the reason. [`rank_locally`] answers it.
fn no_index_note(root: &Path, opts: &MeaningArgs, step: &str, why: &str) -> String {
    let at = main_folder(root).map_or_else(String::new, |main| {
        format!(
            " in the main checkout {}",
            crate::util::fs::to_forward_slash(&main)
        )
    });
    format!(
        "the semantic query \"{}\" {step}{at}, so no semantic index answered ({}); the entries \
         were ranked by their words (BM25 + KG authority) instead",
        clipped(&opts.query),
        clipped_to(why, 300)
    )
}

/// The reason of a failed door call: the message of a refusal, else the error on one line.
fn failure_of(e: &anyhow::Error) -> String {
    match e.downcast_ref::<RecoverableError>() {
        Some(refusal) => refusal.message.clone(),
        None => one_line(e),
    }
}

/// The answer of a `--meaning` query over the box `key` of `root` that no semantic index can give:
/// the entries [`rank_locally`] ranks, with `notes`, which say why. A box that cannot be opened is
/// the error the folder path gives.
fn find_locally(
    root: &Path,
    key: &str,
    opts: &MeaningArgs,
    notes: &[String],
    json: bool,
) -> Result<Outcome> {
    let dir = load_collection_lenient(root, key)?.dir;
    let ranking = rank_locally(root, &[(None, key.to_string())], opts, NO_INDEX);
    let mut answer = ranking.page.clone();
    answer["dir"] = json!(dir);
    let place = Place {
        root,
        elsewhere: false,
    };
    let out = meaning_outcome(&place, key, opts, &answer, 0, Some(ranking), json);
    Ok(with_notes(out, notes, json))
}

/// [`find_locally`] over the collections `targets`: one that cannot be opened is named in the scope.
fn find_many_locally(
    root: &Path,
    targets: &[(String, Address)],
    in_box: Option<&str>,
    opts: &MeaningArgs,
    notes: &[String],
    json: bool,
) -> Outcome {
    let collections: Vec<(Option<String>, String)> = targets
        .iter()
        .map(|(name, address)| (Some(name.clone()), address.to_string()))
        .collect();
    let ranking = rank_locally(root, &collections, opts, NO_INDEX);
    let answer = ranking.page.clone();
    let place = Place {
        root,
        elsewhere: false,
    };
    let out = many_meaning_outcome(&place, targets, in_box, opts, &answer, Some(ranking), json);
    with_notes(out, notes, json)
}

/// `find` of the project at `root` for the arguments `args`, which hold `--meaning`: the context of
/// [`index_context`], the `doc` door on it, and [`find_through`]. A query reads and writes nothing,
/// so it takes no project write lock. An argument that is refused is refused before the context is
/// opened. A context that cannot open leaves no semantic index to ask: [`find_locally`] answers.
pub async fn find_by_meaning(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let asked = match meaning_args(&args) {
        Err(why) => return Ok(not_done(json, &why)),
        // The dispatcher (`is_meaning`) sends no plain `find` here. One that arrives is the plain
        // `find` through the same route, so a dispatch that sent every `find` here would need the
        // context for it, which a test with a context that cannot open shows.
        Ok(asked) => asked,
    };
    let ctx = match index_context(root).await {
        Ok(ctx) => ctx,
        Err(e) => match asked {
            Some((opts, mut notes)) => {
                notes.push(no_index_note(root, &opts, "could not start", &one_line(&e)));
                return find_locally(root, key, &opts, &notes, json);
            }
            None => return Err(e),
        },
    };
    let door = LibrarianDoor::new(&ctx)?;
    find_through(&door, root, key, &args, json).await
}

/// `find --meaning` over the collections `targets` (every collection of the repository, or, with
/// `in_box`, those of that box): the context of [`index_context`], the `doc` door on it, and
/// [`find_many_through`]. As [`find_by_meaning`], a query reads and writes nothing, an argument that
/// is refused is refused before the context is opened, and a context that cannot open is answered by
/// [`find_many_locally`].
pub async fn find_many_by_meaning(
    root: &Path,
    targets: Vec<(String, Address)>,
    in_box: Option<&str>,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let (opts, mut notes) = match meaning_args(&args) {
        Err(why) => return Ok(not_done(json, &why)),
        // The dispatcher sends no such call here; one that arrives is the plain text search.
        Ok(None) => return find_over(root, targets, in_box, &args, json),
        Ok(Some(parsed)) => parsed,
    };
    let ctx = match index_context(root).await {
        Ok(ctx) => ctx,
        Err(e) => {
            notes.push(no_index_note(root, &opts, "could not start", &one_line(&e)));
            return Ok(find_many_locally(
                root, &targets, in_box, &opts, &notes, json,
            ));
        }
    };
    let door = LibrarianDoor::new(&ctx)?;
    find_many_through(&door, root, targets, in_box, &args, json).await
}

/// The collections of the main checkout `main` that a query of a linked worktree searches: all of
/// them, or, `in_box`, those of that box or group.
fn targets_in_main(main: &Path, in_box: Option<&str>) -> Vec<(String, Address)> {
    let all = super::names::collection_targets(main);
    match in_box {
        None => all,
        Some(key) => {
            let below = format!("{key}/");
            all.into_iter()
                .map(|(_, address)| (address.to_string(), address))
                .filter(|(name, _)| name.starts_with(&below))
                .collect()
        }
    }
}

/// `find --meaning` over the collections `targets` of the project folder `root` through `door`,
/// which is on the checkout [`main_folder`] names, or `root`: the entries the semantic index ranks over all of them with
/// one `doc(find)` ([`boxes_query`]), best first, at most `--limit`, each line `<box>  <entry key>
/// <status>  <title>`. In a linked worktree the collections are those of the main checkout
/// ([`targets_in_main`]), and a note says so. A query that did not run, or a worktree whose main
/// checkout opens none of the boxes or has no vector, is answered by [`find_many_locally`], with a
/// note that says no index answered. Arguments without `--meaning` are the plain text search of
/// [`find_over`].
pub async fn find_many_through(
    door: &dyn DocDoor,
    root: &Path,
    targets: Vec<(String, Address)>,
    in_box: Option<&str>,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let (opts, mut notes) = match meaning_args(&args) {
        Err(why) => return Ok(not_done(json, &why)),
        Ok(None) => return find_over(root, targets, in_box, &args, json),
        Ok(Some(parsed)) => parsed,
    };
    let main = main_folder(root);
    let asked = match &main {
        Some(main) => targets_in_main(main, in_box),
        None => targets.clone(),
    };
    let keys: Vec<String> = asked.iter().map(|(_, a)| a.to_string()).collect();
    let pool_limit = opts.limit.saturating_mul(3).max(15);
    let answered = match boxes_query(door, &keys, &opts.query, pool_limit).await {
        Err(e) => Err(failure_of(&e)),
        Ok(answer) if main.is_some() && answer["boxes"] == 0 => {
            Err("no box of this query opens there".to_string())
        }
        Ok(answer) => Ok(answer),
    };
    let answer = match answered {
        Ok(answer) => answer,
        Err(why) => {
            notes.push(no_index_note(root, &opts, "did not run", &why));
            return Ok(find_many_locally(
                root, &targets, in_box, &opts, &notes, json,
            ));
        }
    };
    let ranking = match (zero_vector_chunks(&answer), &main) {
        (None, None) => None,
        (None, Some(main)) => {
            notes.push(main_checkout_note(main));
            None
        }
        (Some(chunks), Some(main)) => {
            notes.push(zero_vectors_note(chunks, Some(main)));
            return Ok(find_many_locally(
                root, &targets, in_box, &opts, &notes, json,
            ));
        }
        (Some(chunks), None) => {
            notes.push(zero_vectors_note(chunks, None));
            let not_searched: BTreeSet<&str> = answer["not_searched"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .filter_map(|n| n["key"].as_str())
                .collect();
            let collections: Vec<(Option<String>, String)> = targets
                .iter()
                .filter(|(_, addr)| !not_searched.contains(addr.to_string().as_str()))
                .map(|(name, addr)| (Some(name.clone()), addr.to_string()))
                .collect();
            let why = format!("0 of {chunks} derived chunks embedded");
            Some(rank_locally(root, &collections, &opts, &why))
        }
    };
    let place = Place {
        root: door.root(),
        elsewhere: main.is_some(),
    };
    Ok(with_notes(
        many_meaning_outcome(&place, &asked, in_box, &opts, &answer, ranking, json),
        &notes,
        json,
    ))
}

/// Common English function/question words excluded when selecting lexical candidates for a
/// natural-language `--meaning` fallback query (unless the query holds no other tokens).
const MEANING_FALLBACK_STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "are", "not", "but", "its", "has", "have",
    "was", "were", "into", "when", "than", "then", "them", "can", "may", "all", "any", "will",
    "must", "only", "also", "how", "why", "what", "who", "where", "which", "does", "did", "been",
    "being", "about", "after", "before", "under", "over", "between", "through", "during",
    "without", "within", "should", "would", "could", "there", "their", "these", "those", "here",
    "such", "each", "other", "more", "most", "some", "very", "just", "out", "off", "per", "via",
    "to", "in", "of", "on", "at", "by", "as", "is", "be", "or", "an", "it", "if", "no", "so", "do",
    "we", "up", "my", "us", "he", "me",
];

/// Returns `Some(chunks)` when `answer["semantic_coverage"]` reports `embedded == 0 && chunks > 0`:
/// the checkout's derived index has chunks to embed, but none has a vector under the current model.
fn zero_vector_chunks(answer: &Value) -> Option<u64> {
    let cov = answer.get("semantic_coverage")?;
    let embedded = cov.get("embedded")?.as_u64()?;
    let chunks = cov.get("chunks")?.as_u64()?;
    (embedded == 0 && chunks > 0).then_some(chunks)
}

/// Explicit fallback note explaining that 0 of `chunks` derived chunks have vectors and naming the
/// command to rebuild them, and the main checkout `main` it is about for a query of a linked worktree.
fn zero_vectors_note(chunks: u64, main: Option<&Path>) -> String {
    let word = if chunks == 1 { "chunk" } else { "chunks" };
    let (of, at) = main.map_or_else(Default::default, |main| {
        let main = crate::util::fs::to_forward_slash(main);
        (
            format!(" of the main checkout {main}"),
            format!(" in {main}"),
        )
    });
    format!(
        "0 of {chunks} derived {word}{of} have vectors; ranked entries locally by BM25 + KG \
         authority instead. Run `codescout call librarian \
         '{{\"action\":\"reindex\",\"scope\":\"project\"}}'`{at} to build vectors"
    )
}

fn tokenize_alnum(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn is_meaningful_fallback_token(tok: &str) -> bool {
    tok.chars().count() >= 2 && !MEANING_FALLBACK_STOP_WORDS.contains(&tok)
}

/// Light, deterministic English inflection stemmer for zero-vector fallback token matching
/// (e.g. `retries` <-> `retry`, `vectors` <-> `vector`, `embedded` <-> `embed`,
/// `cached`/`caching` <-> `cache`, `archived` <-> `archive`). Non-ASCII words pass through
/// untouched so byte-length checks never mangle multibyte text.
fn light_stem(word: &str) -> String {
    if !word.is_ascii() {
        return word.to_string();
    }
    let dedup_trailing = |stem: &str| -> String {
        let bytes = stem.as_bytes();
        if bytes.len() >= 4 {
            let last = bytes[bytes.len() - 1];
            let prev = bytes[bytes.len() - 2];
            if last.is_ascii_alphabetic()
                && last == prev
                && !matches!(last, b's' | b'l' | b'f' | b'z')
            {
                return stem[..stem.len() - 1].to_string();
            }
        }
        stem.to_string()
    };
    let strip_silent_e = |stem: &str| -> String {
        if stem.len() >= 5 && stem.ends_with('e') && !stem.ends_with("ee") {
            stem[..stem.len() - 1].to_string()
        } else {
            stem.to_string()
        }
    };
    if word.len() >= 5 {
        if let Some(stem) = word.strip_suffix("ies") {
            return format!("{stem}y");
        }
        if let Some(stem) = word.strip_suffix("ing") {
            if stem.len() >= 3 {
                return dedup_trailing(stem);
            }
        }
        if let Some(stem) = word.strip_suffix("ed") {
            if stem.len() >= 3 {
                return dedup_trailing(stem);
            }
        }
        if let Some(stem) = word.strip_suffix("es") {
            if stem.len() >= 3
                && (stem.ends_with("sh")
                    || stem.ends_with("ch")
                    || stem.ends_with('x')
                    || stem.ends_with('s')
                    || stem.ends_with('z'))
            {
                return stem.to_string();
            }
        }
    }
    if word.len() >= 4
        && word.ends_with('s')
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && !word.ends_with("is")
    {
        return strip_silent_e(&word[..word.len() - 1]);
    }
    strip_silent_e(word)
}

/// Best matching line in `body` for `rank_lexical_hits`, mirroring its heading/phrase/all-tokens
/// structural tiers.
fn best_matching_line(
    body: &str,
    variants: &[String],
    query_tokens: &[String],
    query_stems: &[String],
) -> Option<String> {
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    struct LineRank {
        phrase_heading: bool,
        phrase: bool,
        all_heading: bool,
        all: bool,
        hits: usize,
        is_heading: bool,
    }
    let mut best: Option<(LineRank, String)> = None;
    let total = query_tokens.len();
    for raw in body.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        let is_heading = trimmed.starts_with('#');
        let has_phrase = !variants.is_empty() && contains_phrase_or_compound(&lower, variants);
        let line_tokens: BTreeSet<String> = tokenize_alnum(&lower).into_iter().collect();
        let line_stems: BTreeSet<String> = line_tokens.iter().map(|t| light_stem(t)).collect();
        let hits = query_tokens
            .iter()
            .zip(query_stems.iter())
            .filter(|(qt, qs)| {
                line_tokens.contains(qt.as_str()) || line_stems.contains(qs.as_str())
            })
            .count();
        if !has_phrase && hits == 0 {
            continue;
        }
        let all_tokens = total > 0 && hits == total;
        let rank = LineRank {
            phrase_heading: has_phrase && is_heading,
            phrase: has_phrase,
            all_heading: all_tokens && is_heading,
            all: all_tokens,
            hits,
            is_heading,
        };
        if best.as_ref().is_none_or(|(best_rank, _)| rank > *best_rank) {
            best = Some((rank, trimmed.to_string()));
        }
    }
    best.map(|(_, line)| line)
}

/// The scope words of a [`LocalRanking`] whose query no semantic index answered; the note names why.
const NO_INDEX: &str = "no semantic index answered";

/// The answer of [`rank_locally`], for a query no vector ranks.
struct LocalRanking {
    /// Why the ranking is local, for the scope line.
    why: String,
    hits: Vec<Value>,
    has_more: bool,
    /// What a box query answers beside its entries: `boxes` (how many opened), `not_searched`,
    /// `unparsed` and `unread`.
    page: Value,
}

/// Scan non-archived entries (including closed entries, matching `--meaning`) across `collections`,
/// select candidates matching meaningful query tokens in title, headings, or body (preferring
/// entries with more distinct token hits), and rank them deterministically via
/// [`rank_lexical_hits`]. It answers a `--meaning` query that no semantic index can: no vectors, no
/// embedder, or no context.
fn rank_locally(
    root: &Path,
    collections: &[(Option<String>, String)],
    opts: &MeaningArgs,
    why: &str,
) -> LocalRanking {
    let raw_tokens = tokenize_alnum(&opts.query);
    let mut meaningful: Vec<String> = Vec::new();
    for tok in &raw_tokens {
        if is_meaningful_fallback_token(tok) && !meaningful.contains(tok) {
            meaningful.push(tok.clone());
        }
    }
    let query_tokens: Vec<String> = if !meaningful.is_empty() {
        meaningful
    } else {
        let mut deduped = Vec::new();
        for tok in raw_tokens {
            if !deduped.contains(&tok) {
                deduped.push(tok);
            }
        }
        deduped
    };
    let query_stems: Vec<String> = query_tokens.iter().map(|t| light_stem(t)).collect();
    let raw_rank_query = if !query_tokens.is_empty() {
        query_tokens.join(" ")
    } else {
        opts.query.trim().to_lowercase()
    };
    let variants = phrase_variants(&raw_rank_query);
    let literal_fallback = opts.query.trim().to_lowercase();

    struct Candidate {
        box_name: Option<String>,
        key: String,
        rel_path: String,
        title: String,
        body: String,
        doc_tokens: BTreeSet<String>,
        matched_line: Option<String>,
        kind: String,
        status: String,
        is_live: bool,
        matched_tokens: usize,
    }

    let mut candidates: Vec<Candidate> = Vec::new();
    let (mut boxes, mut not_searched) = (0, Vec::new());
    let (mut unparsed, mut unread) = (Vec::new(), Vec::new());
    for (box_name, address) in collections {
        let loaded = match load_collection_lenient(root, address) {
            Ok(loaded) => loaded,
            Err(e) => {
                not_searched.push(json!({"key": address, "reason": e.to_string()}));
                continue;
            }
        };
        boxes += 1;
        unparsed.extend(unparsed_only(&loaded).into_iter().map(|p| json!(p)));
        unread.extend(unread_json(loaded.not_read()));
        for row in rows(&loaded) {
            if row.node.archived {
                continue;
            }
            let body = std::fs::read_to_string(root.join(&row.node.rel_path))
                .ok()
                .and_then(|raw| frontmatter::parse(&raw).ok().map(|(_, b)| b.to_owned()))
                .unwrap_or_default();
            let title_lower = row.node.meta.title.to_lowercase();
            let body_lower = body.to_lowercase();

            let (matched_tokens, doc_tokens, matched_line) = if !query_tokens.is_empty() {
                let mut doc_tokens: BTreeSet<String> =
                    tokenize_alnum(&title_lower).into_iter().collect();
                doc_tokens.extend(tokenize_alnum(&body_lower));
                let doc_stems: BTreeSet<String> =
                    doc_tokens.iter().map(|t| light_stem(t)).collect();
                let mut count = query_tokens
                    .iter()
                    .zip(query_stems.iter())
                    .filter(|(qt, qs)| {
                        doc_tokens.contains(qt.as_str()) || doc_stems.contains(qs.as_str())
                    })
                    .count();
                if !variants.is_empty()
                    && (contains_phrase_or_compound(&title_lower, &variants)
                        || contains_phrase_or_compound(&body_lower, &variants))
                {
                    count = count.max(query_tokens.len());
                }
                if count == 0 {
                    continue;
                }
                (count, doc_tokens, None)
            } else if !literal_fallback.is_empty() {
                if !title_lower.contains(&literal_fallback)
                    && !body_lower.contains(&literal_fallback)
                {
                    continue;
                }
                let line = body
                    .lines()
                    .map(str::trim)
                    .find(|l| l.to_lowercase().contains(&literal_fallback))
                    .map(str::to_string);
                (1, BTreeSet::new(), line)
            } else {
                continue;
            };

            candidates.push(Candidate {
                box_name: box_name.clone(),
                key: row.node.key.as_str().to_string(),
                rel_path: row.node.rel_path.clone(),
                title: row.node.meta.title.clone(),
                body,
                doc_tokens,
                matched_line,
                kind: row.node.meta.entry_kind.clone(),
                status: row.node.meta.status.clone(),
                is_live: row.live,
                matched_tokens,
            });
        }
    }

    let page = json!({
        "boxes": boxes,
        "not_searched": not_searched,
        "unparsed": unparsed,
        "unread": unread,
    });
    let why = why.to_string();
    if candidates.is_empty() {
        return LocalRanking {
            why,
            hits: Vec::new(),
            has_more: false,
            page,
        };
    }

    // Prefer entries matching more distinct query tokens so single-token incidental noise does not
    // crowd out multi-token topical hits, while 1-token paraphrased queries still surface cleanly
    // when no multi-token match exists.
    let max_matched = candidates
        .iter()
        .map(|c| c.matched_tokens)
        .max()
        .unwrap_or(0);
    let min_keep = if max_matched <= 1 {
        1
    } else {
        max_matched.div_ceil(2).max(2)
    };
    candidates.retain(|c| c.matched_tokens >= min_keep);
    candidates.sort_by_key(|a| std::cmp::Reverse(a.matched_tokens));

    // Resolve the ranking query for `rank_lexical_hits` against the surviving candidate pool:
    // drop zero-DF natural-language filler tokens (which would otherwise disable all-tokens title
    // and line structural tiers) and map stem-matched tokens (e.g. `retries` -> `retry`) to their
    // dominant surface form in the candidates so BM25 and title/line matching score them.
    let mut effective_tokens: Vec<String> = Vec::new();
    if !query_tokens.is_empty() {
        for (qt, qs) in query_tokens.iter().zip(query_stems.iter()) {
            let mut surface_df: BTreeMap<&str, usize> = BTreeMap::new();
            for c in &candidates {
                for tok in &c.doc_tokens {
                    if tok == qt || light_stem(tok) == *qs {
                        *surface_df.entry(tok.as_str()).or_default() += 1;
                    }
                }
            }
            if let Some((&best_tok, _)) = surface_df.iter().max_by(|(&ta, dfa), (&tb, dfb)| {
                dfa.cmp(dfb)
                    .then_with(|| (ta == qt.as_str()).cmp(&(tb == qt.as_str())))
                    .then_with(|| (ta == qs.as_str()).cmp(&(tb == qs.as_str())))
                    .then_with(|| tb.len().cmp(&ta.len()))
                    .then_with(|| tb.cmp(ta))
            }) {
                let owned = best_tok.to_string();
                if !effective_tokens.contains(&owned) {
                    effective_tokens.push(owned);
                }
            }
        }
    }
    let rank_query = if !effective_tokens.is_empty() {
        effective_tokens.join(" ")
    } else {
        raw_rank_query
    };
    if !effective_tokens.is_empty() {
        let effective_stems: Vec<String> = effective_tokens.iter().map(|t| light_stem(t)).collect();
        let effective_variants = phrase_variants(&rank_query);
        for c in &mut candidates {
            c.matched_line = best_matching_line(
                &c.body,
                &effective_variants,
                &effective_tokens,
                &effective_stems,
            );
        }
    }

    let authority = FindAuthorityIndex::load(root);
    let inputs: Vec<LexicalHitInput<'_>> = candidates
        .iter()
        .map(|c| LexicalHitInput {
            key: &c.key,
            rel_path: &c.rel_path,
            title: &c.title,
            body: &c.body,
            matched_line: c.matched_line.as_deref(),
            kind: &c.kind,
            status: &c.status,
            is_live: Some(c.is_live),
        })
        .collect();
    let order = rank_lexical_hits(root, &authority, &rank_query, &inputs);
    let has_more = order.len() > opts.limit;
    let hits: Vec<Value> = order
        .into_iter()
        .take(opts.limit)
        .map(|idx| {
            let c = &candidates[idx];
            match &c.box_name {
                Some(bx) => json!({
                    "box": bx,
                    "key": c.key,
                    "status": c.status,
                    "title": c.title,
                    "path": c.rel_path,
                }),
                None => json!({
                    "key": c.key,
                    "status": c.status,
                    "title": c.title,
                    "path": c.rel_path,
                }),
            }
        })
        .collect();

    LocalRanking {
        why,
        hits,
        has_more,
        page,
    }
}

/// The answer of [`find_many_through`] for the [`boxes_query`] answer `answer`: one line per entry
/// (`<box>  <entry key>  <status>  <title>`, the box named as `targets` name it), `not searched:`
/// and `not read:` lines, then the scope as the last line: how many entries ranked, how many boxes
/// the semantic index covered, what it includes and leaves out, and, when rows past the page were
/// not seen, that more may match. No entry is exit 0.
fn many_meaning_outcome(
    place: &Place,
    targets: &[(String, Address)],
    in_box: Option<&str>,
    opts: &MeaningArgs,
    answer: &Value,
    ranking: Option<LocalRanking>,
    json: bool,
) -> Outcome {
    let name_of = |key: &str| -> String {
        targets
            .iter()
            .find(|(_, address)| address.to_string() == key)
            .map_or_else(|| key.to_string(), |(name, _)| name.clone())
    };
    let searched = answer["boxes"].as_u64().unwrap_or(0);
    let (hits, has_more, local) = match ranking {
        Some(ranked) => (ranked.hits, ranked.has_more, Some(ranked.why)),
        None => {
            let mut hits: Vec<Value> = answer["entries"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .map(|entry| {
                    let path = entry["path"].as_str().unwrap_or_default();
                    let stem = Path::new(path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default();
                    json!({
                        "box": name_of(entry["box"].as_str().unwrap_or_default()),
                        "key": stem,
                        "status": entry["status"],
                        "title": entry["title"],
                        "path": relative_to(place.root, path),
                    })
                })
                .collect();
            rerank_meaning_hits(place.root, &mut hits);
            let has_more = hits.len() > opts.limit || answer["has_more"].as_bool().unwrap_or(false);
            hits.truncate(opts.limit);
            place.show_hits(&mut hits);
            (hits, has_more, None)
        }
    };
    let not_searched: Vec<(String, String)> = answer["not_searched"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|n| {
            (
                name_of(n["key"].as_str().unwrap_or_default()),
                clipped_to(n["reason"].as_str().unwrap_or_default(), REASON_CLIP),
            )
        })
        .collect();
    let (unread, unparsed) = (place.unread(answer), place.unparsed(answer));
    let over = match in_box {
        Some(key) => format!(
            "{searched} {} of box {key}",
            if searched == 1 {
                "collection"
            } else {
                "collections"
            }
        ),
        None => format!("{searched} {}", if searched == 1 { "box" } else { "boxes" }),
    };
    let mut scope = vec![
        match &local {
            Some(why) => format!("BM25 + KG fallback over {over} ({why})"),
            None => format!("semantic index of {over}"),
        },
        "closed entries included".to_string(),
        "archived entries not searched".to_string(),
    ];
    if !unread.is_empty() {
        let files = if unread.len() == 1 { "file" } else { "files" };
        scope.push(format!("{} {files} not read", unread.len()));
    }
    match unparsed.len() {
        0 => {}
        1 => scope.push(format!(
            "1 file does not parse: {} check",
            super::box_command()
        )),
        n => scope.push(format!(
            "{n} files do not parse: {} check",
            super::box_command()
        )),
    }
    if !not_searched.is_empty() {
        let names: Vec<&str> = not_searched.iter().map(|(k, _)| k.as_str()).collect();
        let word = if names.len() == 1 { "box" } else { "boxes" };
        scope.push(format!(
            "{} {word} not searched: {}",
            names.len(),
            names.join(", ")
        ));
    }
    if local.is_none() && hits.is_empty() && searched > 0 {
        scope.push(format!(
            "an entry the index has not embedded is never ranked: {} find <text> reads the folders",
            super::box_command()
        ));
    }
    if has_more {
        scope.push(format!(
            "more entries may match than the {} shown: raise --limit, or ask a narrower query",
            opts.limit
        ));
    }
    let scope = scope.join("; ");
    let stdout = if json {
        let mut value = json!({
            "shown": true,
            "meaning": opts.query,
            "limit": opts.limit,
            "hits": hits,
            "has_more": has_more,
            "scope": scope,
            "boxes_searched": searched,
            "not_searched_boxes": not_searched
                .iter()
                .map(|(key, reason)| json!({"key": key, "reason": reason}))
                .collect::<Vec<_>>(),
            "unparsed": unparsed,
            "unread": unread,
        });
        for field in ["semantic_coverage", "hints"] {
            if let Some(diagnostic) = answer.get(field) {
                value[field] = diagnostic.clone();
            }
        }
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for hit in &hits {
            text.push_str(&format!(
                "{}  {}  {}  {}\n",
                hit["box"].as_str().unwrap_or_default(),
                hit["key"].as_str().unwrap_or_default(),
                hit["status"].as_str().unwrap_or_default(),
                clipped(hit["title"].as_str().unwrap_or_default())
            ));
        }
        for file in &unread {
            text.push_str(&format!(
                "not read: {}: {}\n",
                clipped_to(file["path"].as_str().unwrap_or_default(), UNREAD_PATH_CLIP),
                clipped(file["reason"].as_str().unwrap_or_default())
            ));
        }
        for (key, reason) in &not_searched {
            text.push_str(&format!("not searched: {key}: {reason}\n"));
        }
        let entries = if hits.len() == 1 { "entry" } else { "entries" };
        text.push_str(&format!(
            "{} {entries} ranked for \"{}\" ({scope})\n",
            hits.len(),
            clipped(&opts.query)
        ));
        if let Some(hints) = answer["hints"].as_object() {
            for hint in hints.values().filter_map(Value::as_str) {
                text.push_str(hint);
                text.push('\n');
            }
        }
        text
    };
    Outcome { code: 0, stdout }
}

/// The entries of the box `key` that the semantic index ranks for `opts.query`, best first, at most
/// `opts.limit`: `box_query` through the door, which the memory route runs too. A query asks for
/// meaning, not state, so a closed entry is ranked with the rest and each line carries its status;
/// archived entries and other boxes are not searched. For a call in a linked worktree `root` the
/// door is on the main checkout: its entries are ranked, and a note says so. A query that did not
/// run (no embedding service, no vector store, a box the main checkout does not hold), or one with
/// no vector to ask, is answered from the box folder of `root` by [`rank_locally`], and a note says
/// that no index answered. A box that cannot be opened there either is the error the folder path
/// gives.
async fn find_meaning(
    door: &dyn DocDoor,
    root: &Path,
    key: &str,
    opts: &MeaningArgs,
    mut notes: Vec<String>,
    json: bool,
) -> Result<Outcome> {
    let main = main_folder(root);
    let pool_limit = opts.limit.saturating_mul(3).max(15);
    let answer = match box_query(door, key, &opts.query, pool_limit).await {
        Ok(answer) => answer,
        Err(e) => {
            notes.push(no_index_note(root, opts, "did not run", &failure_of(&e)));
            return find_locally(root, key, opts, &notes, json);
        }
    };
    let (ranking, unranked) = match (zero_vector_chunks(&answer), &main) {
        (Some(chunks), Some(main)) => {
            notes.push(zero_vectors_note(chunks, Some(main)));
            return find_locally(root, key, opts, &notes, json);
        }
        (Some(chunks), None) => {
            notes.push(zero_vectors_note(chunks, None));
            let why = format!("0 of {chunks} derived chunks embedded");
            let ranking = rank_locally(root, &[(None, key.to_string())], opts, &why);
            (Some(ranking), 0)
        }
        (None, main) => {
            if let Some(main) = main {
                notes.push(main_checkout_note(main));
            }
            // An answer with no entry says what the folder holds that the index did not rank: an
            // entry that is not embedded is never ranked, and this is the only sign of it.
            let unranked = match answer["entries"].as_array() {
                Some(entries) if !entries.is_empty() => 0,
                _ => load_collection_lenient(door.root(), key).map_or(0, |loaded| {
                    rows(&loaded)
                        .iter()
                        .filter(|row| !row.node.archived)
                        .count()
                }),
            };
            (None, unranked)
        }
    };
    let place = Place {
        root: door.root(),
        elsewhere: main.is_some(),
    };
    Ok(with_notes(
        meaning_outcome(&place, key, opts, &answer, unranked, ranking, json),
        &notes,
        json,
    ))
}

/// `abs` (an absolute `/`-separated path) relative to `root`; `abs` itself when it is not under it.
fn relative_to(root: &Path, abs: &str) -> String {
    let root = crate::util::fs::to_forward_slash(root);
    abs.strip_prefix(root.as_str())
        .map_or(abs, |rest| rest.trim_start_matches('/'))
        .to_string()
}

/// The answer of [`find_meaning`] for the `box_query` answer `answer`: one line per entry
/// (`<key>  <status>  <title>`, the key being the file name without `.md`), then the scope: how many
/// entries came back, the folder of the semantic index, what it includes and leaves out, and, when
/// `box_query` says rows past the page were not seen, that more may match. No entry is exit 0.
fn meaning_outcome(
    place: &Place,
    key: &str,
    opts: &MeaningArgs,
    answer: &serde_json::Value,
    unranked: usize,
    ranking: Option<LocalRanking>,
    json: bool,
) -> Outcome {
    let (hits, has_more, local) = match ranking {
        Some(ranked) => (ranked.hits, ranked.has_more, Some(ranked.why)),
        None => {
            let mut hits: Vec<serde_json::Value> = answer["entries"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .map(|entry| {
                    let path = entry["path"].as_str().unwrap_or_default();
                    let stem = Path::new(path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default();
                    json!({
                        "key": stem,
                        "status": entry["status"],
                        "title": entry["title"],
                        "path": relative_to(place.root, path),
                    })
                })
                .collect();
            rerank_meaning_hits(place.root, &mut hits);
            let has_more = hits.len() > opts.limit || answer["has_more"].as_bool().unwrap_or(false);
            hits.truncate(opts.limit);
            place.show_hits(&mut hits);
            (hits, has_more, None)
        }
    };
    let (unread, unparsed) = (place.unread(answer), place.unparsed(answer));
    let dir = place.shown(&relative_to(
        place.root,
        answer["dir"].as_str().unwrap_or_default(),
    ));
    let mut scope = vec![
        match &local {
            Some(why) => format!("BM25 + KG fallback over {dir} ({why})"),
            None => format!("semantic index of {dir}"),
        },
        "closed entries included".to_string(),
        "archived entries and other boxes not searched".to_string(),
    ];
    if !unread.is_empty() {
        let files = if unread.len() == 1 { "file" } else { "files" };
        scope.push(format!("{} {files} not read", unread.len()));
    }
    match unparsed.len() {
        0 => {}
        1 => scope.push(format!(
            "1 file does not parse: {} {key} check",
            super::box_command()
        )),
        n => scope.push(format!(
            "{n} files do not parse: {} {key} check",
            super::box_command()
        )),
    }
    if unranked > 0 {
        let entries = if unranked == 1 { "entry" } else { "entries" };
        scope.push(format!(
            "none of the {unranked} {entries} of the folder ranked, and an entry the index has not \
             embedded is never ranked: {} {key} find <text> reads the folder",
            super::box_command()
        ));
    }
    if has_more {
        scope.push(format!(
            "more entries may match than the {} shown: raise --limit, or ask a narrower query",
            opts.limit
        ));
    }
    let scope = scope.join("; ");
    let stdout = if json {
        let mut value = json!({
            "shown": true,
            "key": key,
            "meaning": opts.query,
            "limit": opts.limit,
            "hits": hits,
            "has_more": has_more,
            "scope": scope,
            "unparsed": unparsed,
            "unread": unread,
        });
        for field in ["semantic_coverage", "hints"] {
            if let Some(diagnostic) = answer.get(field) {
                value[field] = diagnostic.clone();
            }
        }
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for hit in &hits {
            text.push_str(&format!(
                "{}  {}  {}\n",
                hit["key"].as_str().unwrap_or_default(),
                hit["status"].as_str().unwrap_or_default(),
                clipped(hit["title"].as_str().unwrap_or_default())
            ));
        }
        for file in &unread {
            text.push_str(&format!(
                "not read: {}: {}\n",
                clipped_to(file["path"].as_str().unwrap_or_default(), UNREAD_PATH_CLIP),
                clipped(file["reason"].as_str().unwrap_or_default())
            ));
        }
        let entries = if hits.len() == 1 { "entry" } else { "entries" };
        text.push_str(&format!(
            "{} {entries} of {key} ranked for \"{}\" ({scope})\n",
            hits.len(),
            clipped(&opts.query)
        ));
        if let Some(hints) = answer["hints"].as_object() {
            for hint in hints.values().filter_map(serde_json::Value::as_str) {
                text.push_str(hint);
                text.push('\n');
            }
        }
        text
    };
    Outcome { code: 0, stdout }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{call, parse, Repo};
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection;

    /// A ledger `k` with four entries: two live (`new`, `old`), one terminal (`done`) and one
    /// archived (`gone`).
    fn box_of_four() -> Repo {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-01-old",
            "Old one",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-05-new",
            "New one",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-03-done",
            "Done one",
            "fixed",
            "2026-11-03",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-gone",
            "Gone one",
            "open",
            "2026-10-01",
            true,
        );
        r
    }

    fn list_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("list"), rest, false, false)
    }

    /// A box `k` whose readme ranks by `severity` (high first), sinks `zombie` and hints `landed`.
    /// Entries: `low-open` (newest), `high-open` (oldest), `high-zombie`, `mid-landed`, `high-fixed`
    /// (terminal) and `plain-open` (no severity).
    fn ranked_box() -> Repo {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, landed: open, zombie: open, fixed: terminal}\ninitial_status: open\nfields:\n  severity: {type: enum, values: [high, medium, low]}\nrank: [severity]\nsink: [zombie]\nhints: {landed: verify}\n---\nBody.\n",
        );
        let entry = |name: &str,
                     title: &str,
                     status: &str,
                     created: &str,
                     severity: Option<&str>| {
            let sev = severity
                .map(|s| format!("severity: {s}\n"))
                .unwrap_or_default();
            r.write(
                &format!("docs/boxes/k/k/{name}.md"),
                &format!(
                    "---\nentry_kind: f\ntitle: {title}\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{sev}---\n"
                ),
            );
        };
        entry(
            "2026-11-09-low-open",
            "Low open",
            "open",
            "2026-11-09",
            Some("low"),
        );
        entry(
            "2026-11-01-high-open",
            "High open",
            "open",
            "2026-11-01",
            Some("high"),
        );
        entry(
            "2026-11-05-high-zombie",
            "High zombie",
            "zombie",
            "2026-11-05",
            Some("high"),
        );
        entry(
            "2026-11-03-mid-landed",
            "Mid landed",
            "landed",
            "2026-11-03",
            Some("medium"),
        );
        entry(
            "2026-11-02-high-fixed",
            "High fixed",
            "fixed",
            "2026-11-02",
            Some("high"),
        );
        r
    }

    #[test]
    fn list_with_rank_puts_high_first_and_zombie_last() {
        let r = ranked_box();
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-01-high-open  open  high  High open\n\
             2026-11-03-mid-landed  landed  medium  Mid landed — verify\n\
             2026-11-09-low-open  open  low  Low open\n\
             2026-11-05-high-zombie  zombie  high  High zombie\n\
             4 live of 5 entries; 1 terminal and 0 archived are not shown (--all)\n"
        );
    }

    // `list --<declared field> <value>` keeps the entries whose field holds the value, as `--tag`
    // keeps tags; the flag may be written `--severity=high` and its value read without case.
    // mutation: the field flags are read and dropped; the value is compared with case.
    #[test]
    fn list_filters_on_a_declared_field() {
        let r = ranked_box();
        let rows = "2026-11-01-high-open  open  high  High open\n\
                    2026-11-05-high-zombie  zombie  high  High zombie\n";
        // The footer repeats the value as it was typed.
        for (rest, typed) in [
            (&["--severity", "high"][..], "high"),
            (&["--severity=high"][..], "high"),
            (&["--severity", "HIGH"][..], "HIGH"),
        ] {
            let out = list_of(&r, rest);
            assert_eq!(out.code, 0, "{out:?}");
            let want = format!(
                "{rows}3 of 5 entries have severity {typed}; 1 terminal of them not shown (--all)\n"
            );
            assert!(out.stdout.starts_with(&want), "{rest:?}: {}", out.stdout);
        }
    }

    // A value no entry holds names the field and the entries searched; a flag that is no declared
    // field is ignored, and the note names the fields the box declares.
    // mutation: an unknown flag filters everything out; the empty result names no field.
    #[test]
    fn list_names_what_a_field_filter_found_nothing_for() {
        let r = ranked_box();
        let out = list_of(&r, &["--severity", "urgent"]);
        assert!(
            out.stdout
                .contains("no entry has severity urgent among the 4 entries searched"),
            "{}",
            out.stdout
        );
        let out = list_of(&r, &["--nope", "x"]);
        assert!(out.stdout.contains("ignored --nope"), "{}", out.stdout);
        assert!(out.stdout.contains("severity"), "{}", out.stdout);
        assert!(out.stdout.contains("High open"), "{}", out.stdout);
    }

    #[test]
    fn list_shows_the_hint_after_the_title() {
        let r = ranked_box();
        let out = list_of(&r, &[]);
        let line = out
            .stdout
            .lines()
            .find(|l| l.contains("landed"))
            .expect("a landed row");
        assert!(line.ends_with("Mid landed — verify"), "{line}");
    }

    #[test]
    fn list_all_puts_terminal_entries_after_live_ones_with_rank() {
        let r = ranked_box();
        let out = list_of(&r, &["--all"]);
        let keys: Vec<&str> = out
            .stdout
            .lines()
            .map(|l| l.split("  ").next().unwrap())
            .take(5)
            .collect();
        assert_eq!(
            keys,
            [
                "2026-11-01-high-open",
                "2026-11-03-mid-landed",
                "2026-11-09-low-open",
                "2026-11-05-high-zombie",
                "2026-11-02-high-fixed"
            ]
        );
    }

    #[test]
    fn list_json_carries_rank_and_hint() {
        let r = ranked_box();
        r.write(
            "docs/boxes/k/k/2026-11-04-plain-open.md",
            "---\nentry_kind: f\ntitle: Plain\nstatus: open\nstatus_since: 2026-11-04\ncreated: 2026-11-04\n---\n",
        );
        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        let entries = v["entries"].as_array().unwrap();
        let by_key = |k: &str| entries.iter().find(|e| e["key"] == k).unwrap();
        let landed = by_key("2026-11-03-mid-landed");
        assert_eq!(landed["rank"], json!(["medium"]));
        assert_eq!(landed["hint"], "verify");
        let high = by_key("2026-11-01-high-open");
        assert_eq!(high["rank"], json!(["high"]));
        assert!(high.get("hint").is_none(), "{high}");
        let plain = by_key("2026-11-04-plain-open");
        assert!(plain.get("rank").is_none(), "{plain}");
        assert!(plain.get("hint").is_none(), "{plain}");
    }

    #[test]
    fn find_order_is_unchanged_on_a_ranked_box() {
        let r = ranked_box();
        let out = call(&r, Some("k"), Some("find"), &["open"], false, false);
        let keys: Vec<usize> = ["2026-11-09-low-open", "2026-11-01-high-open"]
            .iter()
            .map(|k| {
                out.stdout
                    .find(k)
                    .unwrap_or_else(|| panic!("{k} in {out:?}"))
            })
            .collect();
        assert!(keys[0] < keys[1], "created-desc order: {out:?}");
    }

    /// The key `resolve` takes for `wanted` in the box `k`, or its refusal.
    fn resolved(r: &Repo, wanted: &str) -> Result<String, String> {
        let loaded = load_collection(r.path(), "k").unwrap();
        let rows = rows(&loaded);
        resolve(&rows, wanted, "k").map(|row| row.node.key.as_str().to_string())
    }

    // mutation: pass the wikilink brackets on to the key match.
    #[test]
    fn a_key_written_as_a_wikilink_names_the_same_entry_as_the_bare_key() {
        let r = box_of_four();
        for wanted in [
            "[[2026-11-05-new]]",
            "[[ 2026-11-05-new ]]",
            "  [[2026-11-05-new]]  ",
        ] {
            assert_eq!(
                resolved(&r, wanted).as_deref(),
                Ok("2026-11-05-new"),
                "{wanted:?}"
            );
        }
        // A fragment inside the brackets is read as a fragment; a half-written link is not one.
        assert_eq!(resolved(&r, "[[05-new]]").as_deref(), Ok("2026-11-05-new"));
        assert!(resolved(&r, "[[2026-11-05-new").is_err());
        assert!(resolved(&r, "[[nope]]").unwrap_err().contains("\"nope\""));
    }

    #[test]
    fn list_shows_live_entries_newest_first_and_counts_the_rest() {
        let r = box_of_four();
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-01-old  open  Old one\n\
             2 live of 4 entries; 1 terminal and 1 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn list_all_shows_terminal_and_archived() {
        let r = box_of_four();
        let out = list_of(&r, &["--all"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-03-done  fixed  Done one\n\
             2026-11-01-old  open  Old one\n\
             2026-10-01-gone  open  Gone one\n\
             2 live of 4 entries; all shown\n"
        );
    }

    #[test]
    fn list_status_filters_and_an_undeclared_status_lists_the_declared_ones() {
        let r = box_of_four();
        // A status asked for by name is shown, even a terminal one; an archived entry needs --all.
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             1 of 4 entries have the status fixed\n"
        );
        let out = list_of(&r, &["--status", "open"]);
        assert!(out
            .stdout
            .starts_with("2026-11-05-new  open  New one\n2026-11-01-old"));
        assert!(!out.stdout.contains("gone"), "{out:?}");
        let out = list_of(&r, &["--status", "open", "--all"]);
        assert!(out.stdout.contains("2026-10-01-gone"), "{out:?}");
        assert!(!out.stdout.contains("done"), "{out:?}");

        // A status that fits none of the declared ones is the refusal, with the declared ones.
        let out = list_of(&r, &["--status", "bogus"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            "NOT DONE — \"bogus\" is not a status of `k`, and fits none of them; its statuses are fixed, open\n"
        );
        // A word that means one status (another case, or the start of its name) is read as it.
        for word in ["FIXED", "Fix", "fi"] {
            let out = list_of(&r, &["--status", word]);
            assert_eq!(out.code, 0, "{word}: {out:?}");
            assert!(
                out.stdout.starts_with("2026-11-03-done  fixed"),
                "{word}: {out:?}"
            );
            assert!(
                out.stdout
                    .contains(&format!("note: read the status {word} as fixed")),
                "{word}: {out:?}"
            );
        }
        // A flag without its word, and a word that is no flag, are ignored with a note.
        let out = list_of(&r, &["--status"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("note: `--status` had no status word; ignored"),
            "{out:?}"
        );
        let out = list_of(&r, &["--nonsense"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("note: ignored --nonsense"), "{out:?}");
    }

    #[test]
    fn a_status_with_no_entry_names_what_was_searched() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-a", "A", "open", "2026-11-01", false);
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("no entry has the status fixed among the 1 entries searched"),
            "{out:?}"
        );
    }
    /// Under `--status S` the footer and `hidden` count only what `--all` would add: the archived
    /// entries of status `S`.
    #[test]
    fn a_status_footer_counts_only_the_archived_entries_of_that_status() {
        let r = box_of_four();
        r.entry_with(
            "k",
            "2026-09-01-old-fixed",
            "Old fixed",
            "fixed",
            "2026-09-01",
            true,
        );

        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             2 of 5 entries have the status fixed; 1 archived of them not shown (--all)\n"
        );
        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "fixed"],
            false,
            true,
        );
        assert_eq!(
            parse(&out)["hidden"],
            serde_json::json!({"terminal": 0, "archived": 1})
        );
        // The count is what `--all` adds: one more row.
        let out = list_of(&r, &["--status", "fixed", "--all"]);
        assert_eq!(
            out.stdout
                .lines()
                .filter(|l| l.contains("  fixed  "))
                .count(),
            2
        );

        // `gone` is the one archived entry with status `open`.
        let out = list_of(&r, &["--status", "open"]);
        assert!(
            out.stdout.ends_with(
                "3 of 5 entries have the status open; 1 archived of them not shown (--all)\n"
            ),
            "{out:?}"
        );
    }

    // A filtered `list` counts what the filter matches, not what is live, and names only the hidden
    // classes that hold a match: with `waiting` entries, terminal entries of another status and an
    // archived `open` one, `--status open` must not print `0 terminal`.
    // mutation: the filtered footer counts the live entries, or only the matches that are shown,
    // instead of every match; or it prints a class that hides nothing; or the unfiltered footer
    // takes the filtered wording.
    #[test]
    fn a_filtered_list_footer_counts_the_matches_and_names_only_what_hides() {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, waiting: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n",
        );
        for (name, status) in [
            ("2026-11-06-a", "open"),
            ("2026-11-05-b", "open"),
            ("2026-11-04-w", "waiting"),
            ("2026-11-03-d", "fixed"),
            ("2026-11-02-e", "fixed"),
            ("2026-11-01-f", "fixed"),
        ] {
            r.entry_with("k", name, "T", status, &name[..10], false);
        }
        let json_of = |rest: &[&str]| parse(&call(&r, Some("k"), Some("list"), rest, false, true));

        let out = list_of(&r, &["--status", "open"]);
        assert_eq!(
            out.stdout,
            "2026-11-06-a  open  T\n\
             2026-11-05-b  open  T\n\
             2 of 6 entries have the status open\n"
        );
        let v = json_of(&["--status", "open"]);
        assert_eq!(v["entries"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 0, "archived": 0})
        );

        r.entry_with("k", "2026-10-01-gone", "T", "open", "2026-10-01", true);
        let out = list_of(&r, &["--status", "open"]);
        assert!(
            out.stdout.ends_with(
                "\n3 of 7 entries have the status open; 1 archived of them not shown (--all)\n"
            ),
            "{out:?}"
        );
        let v = json_of(&["--status", "open"]);
        assert_eq!(v["entries"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 0, "archived": 1})
        );
        let out = list_of(&r, &["--status", "open", "--all"]);
        assert!(
            out.stdout
                .ends_with("\n3 of 7 entries have the status open\n"),
            "{out:?}"
        );

        // A filter that hides matches of both classes names both.
        let out = list_of(&r, &["--kind", "f"]);
        assert!(
            out.stdout.ends_with(
                "\n7 of 7 entries have the kind f; 3 terminal and 1 archived of them not shown (--all)\n"
            ),
            "{out:?}"
        );

        // Unfiltered, the footer stays the count of live entries.
        let out = list_of(&r, &[]);
        assert!(
            out.stdout.ends_with(
                "\n3 live of 7 entries; 3 terminal and 1 archived are not shown (--all)\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn resolve_tries_the_normalised_title_equal_before_the_title_holding_it() {
        let r = Repo::new();
        r.ledger("k");
        // No key holds `cache`; one title is `cache`, another only holds it.
        r.entry_with(
            "k",
            "2026-11-01-aaa",
            "Cache policy",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with("k", "2026-11-02-bbb", "Cache", "open", "2026-11-02", false);
        assert_eq!(resolved(&r, "cache").unwrap(), "2026-11-02-bbb");
    }

    #[test]
    fn an_unparsed_file_is_counted_in_the_footer_and_names_check() {
        let r = box_of_four();
        // No `title` and no `created`: the file is no entry.
        r.write(
            "docs/boxes/k/k/2026-11-06-bad.md",
            "---\nentry_kind: f\nstatus: open\n---\n",
        );
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert_eq!(
            last, "1 files do not parse: codescout box k check",
            "{out:?}"
        );
        assert!(!out.stdout.contains("2026-11-06-bad"), "{out:?}");
        assert!(
            out.stdout.contains("2 live of 4 entries;"),
            "an unparsed file is not an entry: {out:?}"
        );

        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        assert_eq!(
            v["unparsed"],
            serde_json::json!(["docs/boxes/k/k/2026-11-06-bad.md"])
        );
    }

    #[test]
    fn a_title_with_a_newline_a_pipe_and_300_characters_is_one_clipped_line_and_whole_in_json() {
        let r = Repo::new();
        r.ledger("k");
        let title = format!("first line\nsecond | line\tthird {}", "x".repeat(300));
        r.entry_with("k", "2026-11-05-t", &title, "open", "2026-11-05", false);

        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout.lines().count(),
            2,
            "one row and the footer: {out:?}"
        );
        let row = out.stdout.lines().next().unwrap();
        let shown = row.strip_prefix("2026-11-05-t  open  ").unwrap();
        assert_eq!(shown.chars().count(), 100, "{shown:?}");
        assert!(shown.ends_with('…'), "{shown:?}");
        assert!(
            shown.starts_with("first line second | line third xxx"),
            "newline and tab become spaces: {shown:?}"
        );

        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        assert_eq!(v["entries"][0]["title"], title.as_str());
    }

    #[test]
    fn list_json_is_one_object_with_the_shape() {
        let r = box_of_four();
        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with("}\n") && out.stdout.matches('\n').count() == 1);
        let v = parse(&out);
        assert_eq!(v["schema_version"], super::super::READ_SCHEMA_VERSION);
        assert_eq!(v["shown"], true);
        assert_eq!(v["key"], "k");
        assert_eq!(v["entries"].as_array().unwrap().len(), 2);
        let entry0 = &v["entries"][0];
        assert!(entry0["bytes"].as_u64().unwrap() > 0, "{entry0}");
        assert_eq!(
            entry0,
            &serde_json::json!({
                "key": "2026-11-05-new",
                "status": "open",
                "title": "New one",
                "kind": "f",
                "created": "2026-11-05",
                "status_since": "2026-11-05",
                "path": "docs/boxes/k/k/2026-11-05-new.md",
                "archived": false,
                "tags": [],
                "anchors": [],
                "fields": {},
                "bytes": entry0["bytes"],
                "now": null,
                "sessions": [],
                "created_by": null,
                "summary": null,
            })
        );
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 1, "archived": 1})
        );
        assert_eq!(v["unparsed"], serde_json::json!([]));
        assert_eq!(v["unread"], serde_json::json!([]));

        let out = call(&r, Some("k"), Some("list"), &["--all"], false, true);
        let v = parse(&out);
        assert_eq!(v["entries"].as_array().unwrap().len(), 4);
        assert_eq!(v["entries"][3]["archived"], true);
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 0, "archived": 0})
        );

        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "bogus"],
            false,
            true,
        );
        assert_eq!(out.code, 2);
        let v = parse(&out);
        assert_eq!(v["done"], false);
        assert!(v["not_done"].as_str().unwrap().contains("bogus"));
    }

    #[test]
    fn list_and_show_json_expose_anchors_and_list_full_includes_body() {
        let r = Repo::new();
        r.ledger("k");
        let h1 = "a".repeat(64);
        let h2 = "b".repeat(64);
        let a1 = format!("src/first.rs#alpha sha256:{h1}");
        let a2 = format!("src/second.rs sha256:{h2}");
        r.write(
            "docs/boxes/k/k/2026-11-05-anchored.md",
            &format!(
                "---\nentry_kind: f\ntitle: Anchored\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\nanchors:\n  - \"{a1}\"\n  - \"{a2}\"\n---\n**When:** on start.\n"
            ),
        );

        let listed = parse(&call(&r, Some("k"), Some("list"), &[], false, true));
        let e = &listed["entries"][0];
        assert_eq!(e["anchors"], serde_json::json!([a1, a2]), "{e}");
        assert!(e.get("body").is_none(), "default list omits body: {e}");

        let listed_full = parse(&call(&r, Some("k"), Some("list"), &["--full"], false, true));
        let ef = &listed_full["entries"][0];
        assert_eq!(ef["anchors"], serde_json::json!([a1, a2]), "{ef}");
        assert_eq!(ef["body"], "**When:** on start.\n", "{ef}");
        assert!(
            listed_full.get("notes").is_none(),
            "--full must not trigger an ignored-flag note: {listed_full}"
        );

        let listed_full_text = call(&r, Some("k"), Some("list"), &["--full"], false, false);
        assert_eq!(listed_full_text.code, 0, "{}", listed_full_text.stdout);
        assert!(
            listed_full_text
                .stdout
                .contains("note: `--full` adds entry bodies to `--json` output only"),
            "text-mode list --full must note that --full is --json-only: {}",
            listed_full_text.stdout
        );

        let shown = parse(&call(
            &r,
            Some("k"),
            Some("show"),
            &["anchored"],
            false,
            true,
        ));
        assert_eq!(shown["anchors"], serde_json::json!([a1, a2]), "{shown}");
        assert_eq!(shown["body"], "**When:** on start.\n", "{shown}");
    }

    #[test]
    fn list_and_show_json_name_the_session_that_created_the_entry() {
        let r = Repo::new();
        r.ledger("k");
        let entry = |name: &str, log: &str| {
            r.write(
                &format!("docs/boxes/k/k/2026-11-05-{name}.md"),
                &format!(
                    "---\nentry_kind: f\ntitle: {name}\nstatus: open\nstatus_since: 2026-11-05\n\
                     created: 2026-11-05\n{log}---\nBody.\n"
                ),
            );
        };
        let id = "ea917d3d-8f7c-4625-b8b4-cc837616ca48";
        entry(
            "agent",
            &format!(
                "log:\n- '2026-11-05 open created codescout:{id}'\n\
                 - '2026-11-05 open confirmed codescout:other'\n"
            ),
        );
        entry(
            "anonymous",
            "log:\n- '2026-11-05 open created codescout:anonymous'\n",
        );
        entry("operator", "log:\n- '2026-11-05 open created operator'\n");
        entry("nolog", "");
        entry(
            "nocreated",
            "log:\n- '2026-11-05 open confirmed codescout:x'\n",
        );
        let expected = [
            ("agent", serde_json::json!(id)),
            ("anonymous", serde_json::Value::Null),
            ("operator", serde_json::Value::Null),
            ("nolog", serde_json::Value::Null),
            ("nocreated", serde_json::Value::Null),
        ];

        let listed = parse(&call(&r, Some("k"), Some("list"), &[], false, true));
        let entries = listed["entries"].as_array().unwrap();
        assert_eq!(entries.len(), expected.len(), "{listed}");
        for (name, want) in &expected {
            let e = entries
                .iter()
                .find(|e| e["key"] == format!("2026-11-05-{name}").as_str())
                .unwrap_or_else(|| panic!("{name} listed: {listed}"));
            assert_eq!(&e["created_by"], want, "list {name}: {e}");
            assert_eq!(e["sessions"], serde_json::json!([]), "list {name}: {e}");

            let shown = parse(&call(&r, Some("k"), Some("show"), &[name], false, true));
            assert_eq!(&shown["created_by"], want, "show {name}: {shown}");
            assert_eq!(
                shown["sessions"],
                serde_json::json!([]),
                "show {name}: {shown}"
            );
        }
    }

    #[test]
    fn an_empty_box_lists_nothing_and_says_so() {
        let r = Repo::new();
        r.ledger("k");
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 live of 0 entries; 0 terminal and 0 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn list_of_an_unknown_box_is_not_shown() {
        let r = Repo::new();
        let out = call(&r, Some("nope"), Some("list"), &[], false, false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
    }
    /// A ledger `t` whose schema declares `topics` as a list, with the given entries: each is
    /// `(stem, status, the topics line or "")`.
    fn topics_box(entries: &[(&str, &str, &str)]) -> Repo {
        let r = Repo::new();
        r.write(
            "docs/boxes/t/t/readme.md",
            "---\ntitle: T\nlifetime: ledger\nentry_kinds: [f]\nfields:\n  topics:\n    type: list\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\n",
        );
        for (stem, status, topics) in entries {
            r.write(
                &format!("docs/boxes/t/t/{stem}.md"),
                &format!("---\nentry_kind: f\ntitle: {stem}\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{topics}---\n"),
            );
        }
        r
    }

    #[test]
    fn list_sums_the_topics_of_the_live_entries_when_the_box_declares_them() {
        let r = topics_box(&[
            ("a", "open", "topics: [\"Gate \"]\n"),
            ("b", "open", "topics: [gate]\n"),
            ("c", "open", "topics: [docs]\n"),
            // A string, not a list: no topic.
            ("d", "open", "topics: gate\n"),
            // A terminal entry is not live: its topic is not counted.
            ("e", "fixed", "topics: [gate, old]\n"),
        ]);
        let out = call(&r, Some("t"), Some("list"), &[], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("topics: "))
                .collect::<Vec<_>>(),
            [&"topics: gate (2), docs (1)"],
            "{out:?}"
        );
        let out = call(&r, Some("t"), Some("list"), &[], false, true);
        assert_eq!(
            parse(&out)["topics"],
            serde_json::json!([{"topic": "gate", "count": 2}, {"topic": "docs", "count": 1}])
        );
    }

    #[test]
    fn the_topics_line_names_at_most_twenty_and_counts_the_rest() {
        // 22 topics: `t00` held by three entries, `t01` by two, the other twenty by one each.
        let mut entries: Vec<(String, String)> = (0..22)
            .map(|i| (format!("e{i:02}"), format!("topics: [t{i:02}]\n")))
            .collect();
        entries.push(("x1".into(), "topics: [t00, t01]\n".into()));
        entries.push(("x2".into(), "topics: [t00]\n".into()));
        let borrowed: Vec<(&str, &str, &str)> = entries
            .iter()
            .map(|(s, t)| (s.as_str(), "open", t.as_str()))
            .collect();
        let r = topics_box(&borrowed);
        let out = call(&r, Some("t"), Some("list"), &[], false, false);
        let line = out
            .stdout
            .lines()
            .find(|l| l.starts_with("topics: "))
            .unwrap_or_else(|| panic!("{out:?}"));
        assert!(
            line.starts_with("topics: t00 (3), t01 (2), t02 (1), t03 (1), "),
            "{line}"
        );
        assert!(line.ends_with(", t19 (1), and 2 more"), "{line}");
        // JSON is for programs: every topic.
        let out = call(&r, Some("t"), Some("list"), &[], false, true);
        assert_eq!(parse(&out)["topics"].as_array().unwrap().len(), 22);
    }

    #[test]
    fn a_box_that_declares_no_topics_lists_no_topics() {
        let r = box_of_four();
        let out = list_of(&r, &[]);
        assert!(!out.stdout.contains("topics"), "{out:?}");
        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        assert!(parse(&out).get("topics").is_none(), "{out:?}");
        // Declared, but no live entry holds a topic.
        let r = topics_box(&[("a", "open", "")]);
        let out = call(&r, Some("t"), Some("list"), &[], false, false);
        assert!(out.stdout.contains("\ntopics: none\n"), "{out:?}");
        let out = call(&r, Some("t"), Some("list"), &[], false, true);
        assert_eq!(parse(&out)["topics"], serde_json::json!([]));
    }

    #[test]
    fn resolve_takes_the_live_entry_over_an_archived_one() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-cache-old",
            "Old cache",
            "open",
            "2026-10-01",
            true,
        );
        r.entry_with(
            "k",
            "2026-10-02-cache-done",
            "Done cache",
            "fixed",
            "2026-10-02",
            false,
        );
        // The fragment fits three keys; one is live, two are not.
        assert_eq!(resolved(&r, "cache").unwrap(), "2026-11-05-cache-policy");
        // Only an archived entry fits: it is taken.
        assert_eq!(resolved(&r, "cache-old").unwrap(), "2026-10-01-cache-old");
    }

    #[test]
    fn resolve_refuses_two_live_matches_and_lists_both() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-05-cache-a",
            "Cache a",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-04-cache-b",
            "Cache b",
            "open",
            "2026-11-04",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-cache-old",
            "Old cache",
            "open",
            "2026-10-01",
            true,
        );
        let err = resolved(&r, "cache").unwrap_err();
        assert!(!err.contains('\n'), "one line: {err:?}");
        assert!(err.contains("2026-11-05-cache-a  Cache a"), "{err}");
        assert!(err.contains("2026-11-04-cache-b  Cache b"), "{err}");
        assert!(
            !err.contains("cache-old"),
            "the archived one is not a tie: {err}"
        );
        // Two archived matches and no live one tie as well.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-10-01-x-a", "Xa", "open", "2026-10-01", true);
        r.entry_with("k", "2026-10-02-x-b", "Xb", "open", "2026-10-02", true);
        assert!(resolved(&r, "x-").is_err());
    }

    #[test]
    fn a_tie_lists_at_most_eight() {
        let r = Repo::new();
        r.ledger("k");
        for i in 1..=10 {
            let day = format!("2026-11-{i:02}");
            r.entry_with("k", &format!("{day}-tie-{i}"), "T", "open", &day, false);
        }
        let err = resolved(&r, "tie").unwrap_err();
        assert_eq!(err.matches("  T").count(), 8, "{err}");
        assert!(err.contains("10 entries"), "{err}");
    }

    #[test]
    fn resolve_tries_the_key_before_the_title() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-alpha", "beta", "open", "2026-11-01", false);
        r.entry_with("k", "2026-11-02-beta", "Alpha", "open", "2026-11-02", false);
        // `beta` fits the key of one entry and the title of the other: the key decides.
        assert_eq!(resolved(&r, "beta").unwrap(), "2026-11-02-beta");
        // An equal key beats a key that merely holds the fragment.
        r.entry_with("k", "a", "One", "open", "2026-11-03", false);
        r.entry_with("k", "ab", "Two", "open", "2026-11-04", false);
        assert_eq!(resolved(&r, "a").unwrap(), "a");
    }

    #[test]
    fn resolve_matches_a_title_by_its_normalised_form() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-01-aaa",
            "Cache policy!",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-02-bbb",
            "Other thing",
            "open",
            "2026-11-02",
            false,
        );
        assert_eq!(resolved(&r, "  cache   POLICY").unwrap(), "2026-11-01-aaa");
        assert_eq!(resolved(&r, "policy").unwrap(), "2026-11-01-aaa");
    }

    #[test]
    fn resolve_refuses_an_empty_or_punctuation_only_fragment() {
        let r = box_of_four();
        for wanted in ["", "   ", "!!!"] {
            let err = resolved(&r, wanted).unwrap_err();
            assert!(!err.contains('\n'), "{wanted:?}: {err:?}");
            assert!(
                err.contains("codescout box k list --all"),
                "{wanted:?}: {err}"
            );
        }
    }

    #[test]
    fn resolve_with_no_match_says_how_many_entries_were_searched() {
        let r = box_of_four();
        let err = resolved(&r, "zzz").unwrap_err();
        assert!(err.contains("among the 4 searched"), "{err}");
        assert!(err.contains("codescout box k list --all"), "{err}");
    }
    #[test]
    fn the_refusals_that_point_at_list_print_the_boxs_own_key() {
        let r = box_of_four();
        let loaded = load_collection(r.path(), "k").unwrap();
        let rows = rows(&loaded);
        // The key is the caller's: a refusal never prints the placeholder `<key>`.
        for wanted in ["zzz", ""] {
            let err = resolve(&rows, wanted, "frictions").err().unwrap();
            assert!(
                err.contains("codescout box frictions list --all"),
                "{wanted:?}: {err}"
            );
            assert!(!err.contains("<key>"), "{wanted:?}: {err}");
        }
    }
    /// An entry of the box `k` with this `title` and body (the text after the frontmatter), status
    /// `open` since 2026-11-05, kind `f`.
    fn entry_with_body(r: &Repo, name: &str, title: &str, archived: bool, body: &str) {
        let archived = if archived {
            "archived: 2026-11-06\n"
        } else {
            ""
        };
        r.write(
            &format!("docs/boxes/k/k/{name}.md"),
            &format!(
                "---\nentry_kind: f\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-05\n\
                 created: 2026-11-05\n{archived}---\n{body}"
            ),
        );
    }

    fn show_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("show"), rest, false, false)
    }

    const SHOW_USAGE: &str = "codescout box <key> show <entry> [--full] [--section H]";

    /// The head `show` prints for the entry `2026-11-05-new` of `entry_with_body`.
    const NEW_HEAD: &str = "2026-11-05-new  [open since 2026-11-05]  f\nNew one\n\
                            path: docs/boxes/k/k/2026-11-05-new.md\n\
                            Record metadata: created=2026-11-05\n\n";

    #[test]
    fn show_prints_the_status_line_and_the_now_section() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Now\n\nnow text\nmore\n\n### Detail\n\nd\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        // The Now section runs to the next heading of its level or above: its `###` child is in it.
        assert_eq!(
            out.stdout,
            format!("{NEW_HEAD}now text\nmore\n\n### Detail\n\nd\n")
        );
    }

    /// Breaks if the text `show` of an entry that waits on an event drops the phrase, so the
    /// backstop date reads as a date someone wrote.
    #[test]
    fn show_names_the_event_an_entry_waits_on() {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, waiting: blocked, fixed: terminal}\ninitial_status: open\nstale_after: 30d\n---\nThe readme body.\n",
        );
        r.write(
            "docs/boxes/k/k/2026-11-05-w.md",
            "---\nentry_kind: f\ntitle: Waits\nstatus: waiting\nstatus_since: 2026-11-05\n\
             created: 2026-11-05\nrevisit_when: a Windows host exists\n---\nbody\n",
        );
        let out = show_of(&r, &["w"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("revisit_when=a Windows host exists · revisit_by=2026-12-05"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn show_without_a_now_section_prints_the_short_body() {
        let r = Repo::new();
        r.ledger("k");
        let prefix = "A note.\n\n## Goal\n\n";
        let body = format!("{prefix}{}\n", "x".repeat(2048 - prefix.len() - 1));
        entry_with_body(&r, "2026-11-05-new", "New one", false, &body);

        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}{body}"));

        let json = show_of(&r, &["new", "--json"]);
        assert_eq!(json.code, 0, "{json:?}");
        let value: Value = serde_json::from_str(&json.stdout).unwrap();
        assert!(value["section"].is_null());
        assert_eq!(value["text"], body);
    }

    #[test]
    fn show_without_a_now_section_lists_the_sections() {
        let r = Repo::new();
        r.ledger("k");
        let prefix = "## Goal\n\ng\n\n## Notes\n\n";
        let padding = "é".repeat((2048 - prefix.len()) / 2);
        let body = format!("{prefix}{padding}\n");
        assert_eq!(body.len(), 2049);
        entry_with_body(&r, "2026-11-05-new", "New one", false, &body);

        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            format!(
                "{NEW_HEAD}no Now section; sections: ## Goal, ## Notes  \
             (--section <heading> or --full)\n"
            )
        );
    }

    #[test]
    fn show_does_not_take_a_heading_that_merely_starts_with_now() {
        let r = Repo::new();
        r.ledger("k");
        let body = "## Nowhere\n\nelsewhere\n\n## Known issues\n\nk\n";
        entry_with_body(&r, "2026-11-05-new", "New one", false, body);
        let out = show_of(&r, &["new", "--json"]);
        assert_eq!(out.code, 0, "{out:?}");
        let value: Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(value["section"].is_null());
        assert_eq!(value["text"], body);
    }

    #[test]
    fn show_full_prints_the_whole_body() {
        let r = Repo::new();
        r.ledger("k");
        let body = "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n";
        entry_with_body(&r, "2026-11-05-new", "New one", false, body);
        let out = show_of(&r, &["new", "--full"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}{body}"));
        // The flag may come first.
        assert_eq!(show_of(&r, &["--full", "new"]).stdout, out.stdout);
    }

    #[test]
    fn show_section_prints_one_section_and_a_miss_lists_the_headings() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new", "--section", "## Notes"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}## Notes\n\nn\n"));
        assert_eq!(
            show_of(&r, &["new", "--section=## Notes"]).stdout,
            out.stdout
        );

        let miss = show_of(&r, &["new", "--section", "## Nope"]);
        assert_eq!(miss.code, 2, "{miss:?}");
        assert_eq!(
            miss.stdout,
            "NOT DONE — no section \"## Nope\" in 2026-11-05-new; its headings: \
             ## Goal, ## Now, ## Notes\n"
        );
    }

    #[test]
    fn show_finds_a_now_section_at_level_three() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n### Now\n\nthree\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}three\n"));
    }
    #[test]
    fn show_takes_the_now_heading_the_entry_has_not_the_first_that_starts_with_now() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Nowhere\n\nelsewhere\n\n## now\n\nreal\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("{NEW_HEAD}real\n"));
    }

    #[test]
    fn show_of_a_now_heading_in_capitals_takes_the_top_level_section_over_its_child() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## NOW\n\ntop\n\n### Now\n\nchild\n\n## Notes\n\nn\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        // The top-level section runs to `## Notes`: its `### Now` child is part of it.
        assert_eq!(out.stdout, format!("{NEW_HEAD}top\n\n### Now\n\nchild\n"));
    }

    #[test]
    fn show_of_an_archived_entry_works_and_says_archived() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            true,
            "## Now\n\nold news\n",
        );
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert_eq!(
            first,
            "2026-11-05-new  [open since 2026-11-05]  f  archived"
        );
        assert!(out
            .stdout
            .contains("path: docs/boxes/k/k/2026-11-05-new.md"));
        assert!(out.stdout.ends_with("old news\n"), "{out:?}");
    }

    const K: &str = "docs/boxes/k/k";

    #[test]
    fn show_lists_the_files_of_the_entry_with_size_and_state() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nn\n");
        r.write(&format!("{K}/files/2026-11-05-new/a.pdf"), "twelve bytes");
        r.write(&format!("{K}/.hidden/2026-11-05-new/b.pdf"), "abc");
        let out = show_of(&r, &["new"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.ends_with(
                "files:\n  - docs/boxes/k/k/.hidden/2026-11-05-new/b.pdf (3 B, hidden)\n  \
                 - docs/boxes/k/k/files/2026-11-05-new/a.pdf (12 B, committed)\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn show_with_a_section_counts_the_files_and_does_not_list_them() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Now\n\nn\n\n## Notes\n\nthe notes\n",
        );
        r.write(&format!("{K}/files/2026-11-05-new/a.pdf"), "twelve bytes");
        r.write(&format!("{K}/.hidden/2026-11-05-new/b.pdf"), "abc");
        let out = show_of(&r, &["new", "--section", "Notes"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with("the notes\nfiles: 2\n"), "{out:?}");
        assert!(!out.stdout.contains("a.pdf"), "{out:?}");
    }

    #[test]
    fn show_json_with_a_section_counts_the_files_and_does_not_list_them() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Now\n\nn\n\n## Notes\n\nthe notes\n",
        );
        r.write(&format!("{K}/files/2026-11-05-new/a.pdf"), "twelve bytes");
        r.write(&format!("{K}/.hidden/2026-11-05-new/b.pdf"), "abc");
        let out = call(
            &r,
            Some("k"),
            Some("show"),
            &["new", "--section", "Notes"],
            false,
            true,
        );
        assert_eq!(out.code, 0, "{out:?}");
        let value = parse(&out);
        assert!(value.get("files").is_none(), "{value}");
        assert_eq!(value["file_count"], 2, "{value}");
        assert!(!out.stdout.contains("a.pdf"), "{out:?}");
    }

    #[test]
    fn show_of_an_entry_with_no_file_prints_no_files_line() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nn\n");
        r.write(&format!("{K}/files/2026-11-05-other/x.txt"), "x");
        let out = show_of(&r, &["new"]);
        assert!(!out.stdout.contains("files:"), "{out:?}");
        let json = call(&r, Some("k"), Some("show"), &["new"], false, true);
        let value = parse(&json);
        assert!(value.get("files").is_none(), "{value}");
    }

    #[test]
    fn show_json_has_files_with_path_bytes_and_state() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nn\n");
        r.write(&format!("{K}/files/2026-11-05-new/a.pdf"), "twelve bytes");
        r.write(&format!("{K}/.hidden/2026-11-05-new/b.pdf"), "abc");
        let out = call(&r, Some("k"), Some("show"), &["new"], false, true);
        let value = parse(&out);
        assert_eq!(
            value["files"],
            json!([
                {"path": "docs/boxes/k/k/.hidden/2026-11-05-new/b.pdf", "bytes": 3, "state": "hidden"},
                {"path": "docs/boxes/k/k/files/2026-11-05-new/a.pdf", "bytes": 12, "state": "committed"},
            ])
        );
    }

    #[test]
    fn show_of_an_archived_entry_lists_the_files_of_its_collection() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", true, "## Now\n\nn\n");
        r.write(&format!("{K}/files/2026-11-05-new/a.pdf"), "twelve bytes");
        let out = show_of(&r, &["new"]);
        assert!(
            out.stdout.ends_with(
                "files:\n  - docs/boxes/k/k/files/2026-11-05-new/a.pdf (12 B, committed)\n"
            ),
            "{out:?}"
        );
    }

    /// A stream keeps an archived entry in its collection folder. Here the collection is named
    /// archive, so stripping that path component would look for the entry's files in the box.
    #[test]
    fn show_of_an_archived_stream_entry_lists_its_files_by_repository_path() {
        let r = Repo::new();
        const COLLECTION: &str = "docs/boxes/k/archive";
        const ENTRY: &str = "2026-11-05-new";
        r.write(
            "docs/boxes/k/readme.md",
            "---\nkind: box\ntitle: K\n---\nBox.\n",
        );
        r.write(
            &format!("{COLLECTION}/readme.md"),
            "---\nkind: collection\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\n\
             initial_status: open\nexit_when: it ships\n---\nThe readme body.\n",
        );
        r.write(
            &format!("{COLLECTION}/{ENTRY}.md"),
            "---\nkind: entry\nentry_kind: f\ntitle: New one\nstatus: open\nstatus_since: 2026-11-05\n\
             created: 2026-11-05\narchived: 2026-11-06\n---\n## Now\n\nn\n",
        );
        let hidden = format!("{COLLECTION}/.hidden/{ENTRY}/b.pdf");
        let committed = format!("{COLLECTION}/files/{ENTRY}/a.pdf");
        r.write(&committed, "twelve bytes");
        r.write(&hidden, "abc");
        let out = call(&r, Some("k/archive"), Some("show"), &["new"], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("  archived\n"), "{out:?}");
        assert!(
            out.stdout.ends_with(&format!(
                "files:\n  - {hidden} (3 B, hidden)\n  - {committed} (12 B, committed)\n"
            )),
            "{out:?}"
        );
        let value = parse(&call(
            &r,
            Some("k/archive"),
            Some("show"),
            &["new"],
            false,
            true,
        ));
        assert_eq!(value["archived"], json!(true));
        let files = value["files"].as_array().unwrap();
        assert_eq!(files.len(), 2, "{value}");
        assert_eq!(files[0]["path"], json!(hidden));
        assert_eq!(files[1]["path"], json!(committed));
    }

    #[test]
    fn show_lists_nested_files_and_a_readme_md_as_a_file() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nn\n");
        r.write(&format!("{K}/files/2026-11-05-new/sub/x.py"), "print()");
        r.write(&format!("{K}/files/2026-11-05-new/readme.md"), "# hi\n");
        let out = show_of(&r, &["new"]);
        assert!(
            out.stdout.ends_with(
                "files:\n  - docs/boxes/k/k/files/2026-11-05-new/readme.md (5 B, committed)\n  \
                 - docs/boxes/k/k/files/2026-11-05-new/sub/x.py (7 B, committed)\n"
            ),
            "{out:?}"
        );
        // The markdown file is no entry: the box still holds one.
        let list = call(&r, Some("k"), Some("list"), &["--all"], false, false);
        assert!(list.stdout.contains("1 live of 1 entries"), "{list:?}");
    }

    #[test]
    fn show_cuts_the_files_at_twenty_and_json_is_whole() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nn\n");
        for i in 0..23 {
            r.write(&format!("{K}/files/2026-11-05-new/f{i:02}.txt"), "x");
        }
        let out = show_of(&r, &["new"]);
        assert_eq!(out.stdout.matches("\n  - ").count(), 20, "{out:?}");
        assert!(
            out.stdout.ends_with(
                "  - docs/boxes/k/k/files/2026-11-05-new/f19.txt (1 B, committed)\n  … 3 more: --json lists all\n"
            ),
            "{out:?}"
        );
        let json = call(&r, Some("k"), Some("show"), &["new"], false, true);
        let value = parse(&json);
        assert_eq!(value["files"].as_array().unwrap().len(), 23);
    }

    #[cfg(unix)]
    #[test]
    fn show_lists_a_link_to_a_file_by_name_and_skips_a_link_to_a_folder_and_a_loop() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nn\n");
        let dir = r.path().join(K).join("files/2026-11-05-new");
        r.write(&format!("{K}/files/2026-11-05-new/real.txt"), "hello");
        std::os::unix::fs::symlink(dir.join("real.txt"), dir.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("loop")).unwrap();
        std::os::unix::fs::symlink(dir.join("gone"), dir.join("dangling")).unwrap();
        let out = show_of(&r, &["new"]);
        assert!(
            out.stdout.ends_with(
                "files:\n  - docs/boxes/k/k/files/2026-11-05-new/link.txt (5 B, committed)\n  \
                 - docs/boxes/k/k/files/2026-11-05-new/real.txt (5 B, committed)\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn show_without_an_entry_is_not_done_with_the_usage() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nx\n");
        for rest in [&[][..], &["--full"][..]] {
            let out = show_of(&r, rest);
            assert_eq!(out.code, 2, "{rest:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
            assert!(out.stdout.contains(SHOW_USAGE), "{out:?}");
            assert_eq!(out.stdout.lines().count(), 1, "{out:?}");
        }
    }

    #[test]
    fn show_reads_full_with_section_a_bad_flag_and_a_second_entry_and_says_so() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nx\n");
        for (rest, note) in [
            (
                &["new", "--full", "--section", "## Now"][..],
                "`--full` ignored: `--section` shows one section",
            ),
            (&["new", "--bogus"][..], "ignored --bogus"),
            (
                &["new", "other"][..],
                "`show` shows one entry; ignored other",
            ),
            (
                &["new", "--section"][..],
                "`--section` had no heading; ignored",
            ),
        ] {
            let out = show_of(&r, rest);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            assert!(
                out.stdout.starts_with("2026-11-05-new"),
                "{rest:?}: {out:?}"
            );
            assert!(
                out.stdout.contains(&format!("note: {note}")) || out.stdout.contains(note),
                "{rest:?}: {out:?}"
            );
        }
        // No entry named: the one refusal, since there is nothing to show.
        let out = show_of(&r, &["--full"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains(SHOW_USAGE), "{out:?}");
    }

    #[test]
    fn show_of_no_match_names_the_box_key_and_a_tie_lists_both() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-cache-a", "Cache a", false, "## Now\n\nx\n");
        entry_with_body(&r, "2026-11-04-cache-b", "Cache b", false, "## Now\n\ny\n");
        let none = show_of(&r, &["zzz"]);
        assert_eq!(none.code, 2, "{none:?}");
        assert!(
            none.stdout.contains("codescout box k list --all"),
            "{none:?}"
        );
        let tie = show_of(&r, &["cache"]);
        assert_eq!(tie.code, 2, "{tie:?}");
        assert!(tie.stdout.contains("2026-11-05-cache-a"), "{tie:?}");
        assert!(tie.stdout.contains("2026-11-04-cache-b"), "{tie:?}");
    }

    #[test]
    fn show_json_is_one_object_with_the_shape() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-new",
            "New one",
            false,
            "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n",
        );
        let json_of = |rest: &[&str]| {
            let out = call(&r, Some("k"), Some("show"), rest, false, true);
            assert_eq!(out.code, 0, "{out:?}");
            assert!(out.stdout.ends_with('\n') && !out.stdout.trim_end().contains('\n'));
            parse(&out)
        };
        let now = json_of(&["new"]);
        let headings = serde_json::json!(["## Goal", "## Now", "## Notes"]);
        assert!(now["bytes"].as_u64().unwrap() > 0, "{now}");
        assert_eq!(
            now,
            serde_json::json!({
                "schema_version": super::super::READ_SCHEMA_VERSION,
                "shown": true,
                "key": "2026-11-05-new",
                "status": "open",
                "created": "2026-11-05",
                "status_since": "2026-11-05",
                "metadata": {"created": "2026-11-05", "status_since": "2026-11-05"},
                "fields": {},
                "anchors": [],
                "kind": "f",
                "title": "New one",
                "path": "docs/boxes/k/k/2026-11-05-new.md",
                "archived": false,
                "bytes": now["bytes"],
                "body": "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n",
                "now": "now text",
                "sessions": [],
                "created_by": null,
                "summary": "g",
                "section": "Now",
                "text": "now text",
                "sections": headings,
                "edges": {
                    "outgoing": [],
                    "incoming": [],
                    "ready": true,
                    "in_cycle": false,
                    "waiting_on": [],
                    "dependency_abandoned": [],
                    "conflicts": [],
                    "suspect": [],
                    "peer_activity": [],
                },
            })
        );
        let full = json_of(&["new", "--full"]);
        assert_eq!(full["section"], serde_json::Value::Null);
        assert_eq!(
            full["text"],
            "## Goal\n\ng\n\n## Now\n\nnow text\n\n## Notes\n\nn\n"
        );
        let one = json_of(&["new", "--section", "notes"]);
        assert_eq!(one["section"], "## Notes");
        assert_eq!(one["text"], "## Notes\n\nn");
        // No Now section: `section` is null, and the headings are still listed.
        entry_with_body(&r, "2026-11-06-bare", "Bare", false, "## Goal\n\ng\n");
        let bare = json_of(&["bare"]);
        assert_eq!(bare["section"], serde_json::Value::Null);
        assert_eq!(bare["sections"], serde_json::json!(["## Goal"]));
        // A refusal is the `done:false` shape.
        let refused = call(&r, Some("k"), Some("show"), &[], false, true);
        assert_eq!(refused.code, 2);
        assert_eq!(parse(&refused)["done"], false);
    }

    #[test]
    fn show_json_has_the_archived_key_that_list_json_has() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-new", "New one", false, "## Now\n\nx\n");
        entry_with_body(&r, "2026-11-04-old", "Old one", true, "## Now\n\ny\n");
        for (name, archived) in [("new", false), ("old", true)] {
            let shown = parse(&call(&r, Some("k"), Some("show"), &[name], false, true));
            assert_eq!(shown["archived"], archived, "{name}: {shown}");
        }
        // The same name and type as the entries of `list --json` (both entries are created on the
        // same day, so the key orders them).
        let listed = parse(&call(&r, Some("k"), Some("list"), &["--all"], false, true));
        let flags: Vec<(&str, bool)> = listed["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["key"].as_str().unwrap(), e["archived"].as_bool().unwrap()))
            .collect();
        assert_eq!(flags, [("2026-11-04-old", true), ("2026-11-05-new", false)]);
    }

    #[test]
    fn clipped_cuts_between_characters_and_keeps_the_ellipsis_rule_at_the_boundary() {
        // 2-, 3- and 4-byte characters: the cut counts characters, so it never lands inside one.
        for unit in ["é", "日", "𝔘"] {
            let exact = unit.repeat(TITLE_CLIP);
            assert_eq!(clipped(&exact), exact, "{unit}: exactly the clip is whole");
            let one_over = unit.repeat(TITLE_CLIP + 1);
            let cut = clipped(&one_over);
            assert_eq!(cut.chars().count(), TITLE_CLIP, "{unit}");
            assert_eq!(
                cut,
                format!("{}…", unit.repeat(TITLE_CLIP - 1)),
                "{unit}: one over the clip loses one more character for the ellipsis"
            );
        }
        // The cut counts characters (`char`s), not graphemes. With `max = 4` it keeps three
        // characters, `a`, `e` and the combining mark, so it falls after the mark and splits no
        // grapheme; with `max = 3` it keeps two, `a` and `e`, and drops the mark that belongs to
        // the `e`.
        let text = "ae\u{301}ae\u{301}ae\u{301}";
        assert_eq!(clipped_to(text, 4), "ae\u{301}…");
        assert_eq!(clipped_to(text, 3), "ae…");
    }

    #[test]
    fn clipped_puts_the_unicode_line_and_paragraph_separators_on_one_line() {
        assert_eq!(clipped("a\u{2028}b\u{2029}c\u{85}d\ne"), "a b c d e");
        assert_eq!(clipped_to("ab\u{2028}cd", 4), "ab …");
    }

    #[test]
    fn a_terminal_status_shows_its_entries_and_hides_only_the_archived_ones() {
        // `--status fixed` is a terminal status: its entries are searched without `--all`, so none
        // is hidden as terminal, and only the archived one is left for `--all`.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-a", "A", "open", "2026-11-01", false);
        r.entry_with("k", "2026-09-01-gone", "Gone", "fixed", "2026-09-01", true);
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(
            out.stdout,
            "no entry has the status fixed among the 1 entries searched; \
             --all searches the 1 archived ones too\n\
             1 of 2 entries have the status fixed; 1 archived of them not shown (--all)\n"
        );
        r.entry_with("k", "2026-11-02-done", "Done", "fixed", "2026-11-02", false);
        let out = list_of(&r, &["--status", "fixed"]);
        assert!(
            out.stdout.starts_with("2026-11-02-done  fixed  Done\n"),
            "{out:?}"
        );
        let json = parse(&call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "fixed"],
            false,
            true,
        ));
        assert_eq!(
            json["hidden"],
            serde_json::json!({"terminal": 0, "archived": 1})
        );
    }

    #[test]
    fn show_clips_the_title_line_and_the_json_title_is_whole() {
        let r = Repo::new();
        r.ledger("k");
        let long = "x".repeat(300);
        entry_with_body(&r, "2026-11-05-new", &long, false, "## Now\n\nx\n");
        let out = show_of(&r, &["new"]);
        let title = out.stdout.lines().nth(1).unwrap();
        assert_eq!(title.chars().count(), TITLE_CLIP, "{title}");
        assert!(title.ends_with('…'));
        let json = parse(&call(&r, Some("k"), Some("show"), &["new"], false, true));
        assert_eq!(json["title"], long.as_str());
    }
    fn find_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("find"), rest, false, false)
    }
    /// `find_all` in `r` for `rest`.
    fn find_all_of(r: &Repo, rest: &[&str], json: bool) -> Outcome {
        let args: Vec<String> = rest.iter().map(|s| s.to_string()).collect();
        find_all(r.path(), &args, json).unwrap()
    }

    #[test]
    fn find_all_names_the_box_of_each_hit() {
        let r = Repo::new();
        r.ledger("a");
        r.ledger("runtime");
        r.entry_with(
            "a",
            "2026-11-05-a1",
            "lock wait",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "runtime",
            "2026-11-06-r1",
            "lock wait",
            "open",
            "2026-11-06",
            false,
        );
        r.entry_with(
            "a",
            "2026-11-07-a2",
            "unrelated",
            "open",
            "2026-11-07",
            false,
        );
        let out = find_all_of(&r, &["lock"], false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert!(
            lines.contains(&"a  2026-11-05-a1  open  lock wait"),
            "{out:?}"
        );
        assert!(
            lines.contains(&"runtime  2026-11-06-r1  open  lock wait"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("unrelated"), "{out:?}");
        let scope = lines.last().unwrap();
        assert!(
            scope.starts_with("2 of 3 live entries of 2 boxes hold \"lock\""),
            "{scope}"
        );
    }

    #[test]
    fn find_all_names_a_box_it_could_not_search_with_its_reason() {
        let r = Repo::new();
        r.ledger("a");
        r.entry_with(
            "a",
            "2026-11-05-a1",
            "lock wait",
            "open",
            "2026-11-05",
            false,
        );
        r.write(
            "docs/boxes/bad/bad/readme.md",
            "---\ntitle: [unclosed\n---\n",
        );
        let out = find_all_of(&r, &["lock"], false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains("a  2026-11-05-a1  open  lock wait\n"),
            "{out:?}"
        );
        let line = out
            .stdout
            .lines()
            .find(|l| l.starts_with("not searched: bad: "))
            .unwrap_or_else(|| panic!("{out:?}"));
        assert!(line.contains("readme.md"), "{line}");
        let scope = out.stdout.lines().last().unwrap();
        assert!(scope.contains("1 box not searched: bad"), "{scope}");
        let json = parse(&find_all_of(&r, &["lock"], true));
        assert_eq!(json["not_searched_boxes"][0]["key"], "bad", "{json}");
        assert_eq!(json["hits"][0]["box"], "a", "{json}");
        assert_eq!(json["hits"][0]["key"], "2026-11-05-a1", "{json}");
    }
    #[test]
    fn find_all_names_the_files_that_do_not_parse_in_its_scope_and_json() {
        let r = Repo::new();
        r.ledger("a");
        r.ledger("b");
        r.entry_with(
            "a",
            "2026-11-05-a1",
            "lock wait",
            "open",
            "2026-11-05",
            false,
        );
        // No `title` and no `created`: the file is no entry.
        r.write(
            "docs/boxes/b/b/2026-11-06-bad.md",
            "---\nentry_kind: f\nstatus: open\n---\n",
        );
        let out = find_all_of(&r, &["zzz"], false);
        assert_eq!(out.code, 0, "{out:?}");
        let scope = out.stdout.lines().last().unwrap();
        assert!(
            scope.contains("1 file does not parse: b (1); codescout box <key> check"),
            "{scope}"
        );
        let json = parse(&find_all_of(&r, &["zzz"], true));
        // `unparsed` is the paths of every box, as single-box `find` and `list` give them; the
        // count beside it.
        assert_eq!(
            json["unparsed"],
            serde_json::json!(["docs/boxes/b/b/2026-11-06-bad.md"]),
            "{json}"
        );
        assert_eq!(json["unparsed_count"], 1, "{json}");
        assert_eq!(json["unparsed_boxes"][0]["key"], "b", "{json}");
        assert_eq!(json["unparsed_boxes"][0]["count"], 1, "{json}");
        assert_eq!(
            json["unparsed_boxes"][0]["files"],
            serde_json::json!(["docs/boxes/b/b/2026-11-06-bad.md"]),
            "{json}"
        );
        // A tree whose files all parse says nothing of it.
        let clean = Repo::new();
        clean.ledger("a");
        let out = find_all_of(&clean, &["zzz"], false);
        assert!(!out.stdout.contains("do not parse"), "{out:?}");
        let v = parse(&find_all_of(&clean, &["zzz"], true));
        assert_eq!(v["unparsed"], serde_json::json!([]), "{v}");
        assert_eq!(v["unparsed_count"], 0, "{v}");
    }

    #[test]
    fn find_all_counts_the_terminal_and_archived_entries_of_every_box() {
        let r = box_of_four();
        r.ledger("b");
        r.entry_with("b", "2026-11-01-b1", "B one", "open", "2026-11-01", false);
        r.entry_with("b", "2026-11-02-b2", "B two", "fixed", "2026-11-02", false);
        r.entry_with(
            "b",
            "2026-11-03-b3",
            "B three",
            "fixed",
            "2026-11-03",
            false,
        );
        r.entry_with("b", "2026-10-01-b4", "B four", "fixed", "2026-10-01", true);
        // `k`: 2 live, 1 terminal, 1 archived; `b`: 1 live, 2 terminal, 1 archived.
        let out = find_all_of(&r, &["zzz"], false);
        let scope = out.stdout.lines().last().unwrap();
        assert!(
            scope.starts_with("0 of 3 live entries of 2 boxes hold \"zzz\""),
            "{scope}"
        );
        assert!(
            scope.contains("3 terminal and 2 archived not searched: --all"),
            "{scope}"
        );
        let v = parse(&find_all_of(&r, &["zzz"], true));
        assert_eq!(v["searched"], 3, "{v}");
        assert_eq!(
            v["not_searched"],
            serde_json::json!({"terminal": 3, "archived": 2}),
            "{v}"
        );
        // With `--all` every entry is searched.
        let v = parse(&find_all_of(&r, &["zzz", "--all"], true));
        assert_eq!(v["searched"], 8, "{v}");
    }

    #[test]
    fn find_all_takes_all_and_refuses_meaning_and_an_empty_text() {
        let r = Repo::new();
        r.ledger("a");
        r.entry_with("a", "2026-11-05-a1", "lock", "fixed", "2026-11-05", false);
        let out = find_all_of(&r, &["lock"], false);
        assert!(!out.stdout.contains("  fixed  "), "{out:?}");
        let out = find_all_of(&r, &["lock", "--all"], false);
        assert!(
            out.stdout.contains("a  2026-11-05-a1  fixed  lock\n"),
            "{out:?}"
        );
        let out = find_all_of(&r, &["--meaning", "q"], false);
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            "NOT DONE — `--meaning` asks the semantic index, which runs in `run` and not in \
             `evaluate`: nothing is searched here\n"
        );
        let out = find_all_of(&r, &["  "], false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with("NOT DONE — `find` needs a text"),
            "{out:?}"
        );
    }

    #[test]
    fn find_matches_title_and_body_without_case() {
        let r = Repo::new();
        r.ledger("k");
        // A title hit (created last, so first), a body hit on the second line of the body (line 9
        // of the file: the frontmatter takes 7), and a miss.
        r.entry_with(
            "k",
            "2026-11-05-a",
            "Parser Crash",
            "open",
            "2026-11-06",
            false,
        );
        entry_with_body(
            &r,
            "2026-11-04-b",
            "Other",
            false,
            "line one\nThe PARSER failed here\nlast\n",
        );
        entry_with_body(&r, "2026-11-03-c", "Third", false, "unrelated\n");
        let out = find_of(&r, &["parser"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-a  open  Parser Crash\n\
             2026-11-04-b  open  Other\n  L9: The PARSER failed here\n\
             2 of 3 live entries of k hold \"parser\" (title and body; 0 terminal and 0 archived \
             not searched: --all)\n"
        );
        // Several arguments are one text.
        let out = find_of(&r, &["failed", "here"]);
        assert!(out.stdout.contains("2026-11-04-b"), "{out:?}");
        assert!(out.stdout.contains("hold \"failed here\""), "{out:?}");
    }

    #[test]
    fn find_takes_regex_characters_literally() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-lit", "Literal", false, "call a.b( now\n");
        entry_with_body(&r, "2026-11-04-dot", "Dot", false, "call axb( now\n");
        entry_with_body(&r, "2026-11-03-par", "Par", false, "a.b without paren\n");
        let out = find_of(&r, &["a.b("]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("2026-11-05-lit"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-04-dot"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-03-par"), "{out:?}");
        assert!(out.stdout.contains("1 of 3 live entries"), "{out:?}");
    }

    /// A text of several words that no entry holds as one text is searched by word: the entries
    /// that hold every word, in the title or in any line of the body, each with the line that holds
    /// the most of the words, and one note that says what was searched.
    // mutation: in `find_in`, list an entry that holds `any` word of the text (`all` -> `any`);
    // `2026-11-03-one` is then listed.
    #[test]
    fn find_of_several_words_that_no_entry_holds_as_one_text_lists_the_entries_that_hold_every_word(
    ) {
        let r = Repo::new();
        r.ledger("k");
        // The title holds one word and the body holds the other.
        entry_with_body(
            &r,
            "2026-11-05-split",
            "Parser Crash",
            false,
            "the lexer FAILED\n",
        );
        // A line of the body holds one word, and a later line holds both.
        entry_with_body(
            &r,
            "2026-11-04-lines",
            "Other",
            false,
            "parser only\nfailed in the parser\n",
        );
        // One word of the two.
        entry_with_body(&r, "2026-11-03-one", "Third", false, "the parser stopped\n");
        let out = find_of(&r, &["parser", "failed"]);
        assert_eq!(out.code, 0, "{out:?}");
        // The three entries have one `created`, so the key orders them.
        assert_eq!(
            out.stdout,
            "2026-11-04-lines  open  Other\n  L9: failed in the parser\n\
             2026-11-05-split  open  Parser Crash\n  L8: the lexer FAILED\n\
             2 of 3 live entries of k hold every word of \"parser failed\" (title and body; \
             0 terminal and 0 archived not searched: --all)\n\
             note: no entry searched holds \"parser failed\" as one text; searched for the \
             entries that hold every word of it\n"
        );
        // `--json` carries the same note, and the hits.
        let json = parse(&call(
            &r,
            Some("k"),
            Some("find"),
            &["parser", "failed"],
            false,
            true,
        ));
        assert_eq!(json["hits"].as_array().unwrap().len(), 2, "{json}");
        assert_eq!(json["text"], "parser failed", "{json}");
        assert!(
            json["notes"][0]
                .as_str()
                .unwrap()
                .contains("every word of it"),
            "{json}"
        );
    }

    /// The line of a hit by word is the first of the lines that hold the most words, and there is
    /// none when no line of the body holds a word.
    // mutation: in `line_with_most_words`, `held > best` -> `held >= best`; the last of the two
    // fullest lines is then given, and a line that holds no word where there is none to give.
    #[test]
    fn line_with_most_words_is_the_first_of_the_fullest_lines_or_none() {
        let file = "---\ntitle: t\n---\nalpha here\nalpha and beta\nBETA with ALPHA\nnothing\n";
        let body = file.rsplit_once("---\n").unwrap().1;
        assert_eq!(
            line_with_most_words(file, body, &["alpha", "beta"]),
            Some((5, "alpha and beta".to_string()))
        );
        assert_eq!(line_with_most_words(file, body, &["zeta"]), None);
    }

    /// A text that an entry holds is the answer: an entry that holds only its words is not listed,
    /// and there is no note.
    // mutation: in `find`, read the text by word without the test `hits == 0`; `2026-11-04-words`
    // is then listed.
    #[test]
    fn find_of_a_text_that_an_entry_holds_is_not_searched_by_word() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(
            &r,
            "2026-11-05-text",
            "One",
            false,
            "the parser failed here\n",
        );
        entry_with_body(&r, "2026-11-04-words", "Two", false, "failed\nparser\n");
        let out = find_of(&r, &["parser", "failed"]);
        assert_eq!(
            out.stdout,
            "2026-11-05-text  open  One\n  L8: the parser failed here\n\
             1 of 2 live entries of k hold \"parser failed\" (title and body; 0 terminal and 0 \
             archived not searched: --all)\n"
        );
    }

    /// Several words that no entry holds, as one text or apart: the scope line and the note say
    /// both. A text of one word has no second reading, so its zero stays as it was
    /// (`find_with_no_hit_is_exit_0_and_names_what_it_searched`).
    #[test]
    fn find_of_several_words_that_no_entry_holds_names_both_searches() {
        let r = box_of_four();
        let out = find_of(&r, &["zzz", "yyy"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 of 2 live entries of k hold every word of \"zzz yyy\" (title and body; 1 terminal \
             and 1 archived not searched: --all)\n\
             note: no entry searched holds \"zzz yyy\" as one text; searched for the entries that \
             hold every word of it\n"
        );
    }

    /// Without a box key the two readings are of the whole search: the words are searched only when
    /// no box holds the text, so one answer never mixes the hits of the two.
    // mutation: in `find_in`, read the text by word when the one box has no hit; the answer then
    // lists `2026-11-05-a1` beside the entry that holds the text.
    #[test]
    fn find_all_searches_by_word_only_when_no_box_holds_the_text() {
        let r = Repo::new();
        r.ledger("a");
        r.ledger("runtime");
        r.entry_with(
            "a",
            "2026-11-05-a1",
            "wait lock",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "runtime",
            "2026-11-06-r1",
            "lock held then a wait",
            "open",
            "2026-11-06",
            false,
        );
        r.entry_with("a", "2026-11-07-a2", "lock", "open", "2026-11-07", false);
        let out = find_all_of(&r, &["lock", "wait"], false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert!(
            lines.contains(&"a  2026-11-05-a1  open  wait lock"),
            "{out:?}"
        );
        assert!(
            lines.contains(&"runtime  2026-11-06-r1  open  lock held then a wait"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("2026-11-07-a2"), "{out:?}");
        assert!(
            lines[lines.len() - 2]
                .starts_with("2 of 3 live entries of 2 boxes hold every word of \"lock wait\""),
            "{out:?}"
        );
        assert_eq!(
            lines[lines.len() - 1],
            "note: no entry searched holds \"lock wait\" as one text; searched for the entries \
             that hold every word of it",
            "{out:?}"
        );
        let json = parse(&find_all_of(&r, &["lock", "wait"], true));
        assert_eq!(json["hits"].as_array().unwrap().len(), 2, "{json}");
        assert_eq!(json["notes"].as_array().unwrap().len(), 1, "{json}");

        // One box now holds the text: that entry is the answer, with no note.
        r.entry_with(
            "runtime",
            "2026-11-08-r2",
            "lock wait",
            "open",
            "2026-11-08",
            false,
        );
        let out = find_all_of(&r, &["lock", "wait"], false);
        assert!(out.stdout.contains("2026-11-08-r2"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-05-a1"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-06-r1"), "{out:?}");
        assert!(!out.stdout.contains("note:"), "{out:?}");
        assert!(
            out.stdout
                .contains("1 of 4 live entries of 2 boxes hold \"lock wait\""),
            "{out:?}"
        );
    }

    /// A keyless `show` looks in the other collections of a repository that has no root ledger. A
    /// root ledger that is there and cannot be loaded is still an error.
    // mutation: in `show_in`, drop the arm of a missing ledger, its `widen` or its `is_missing`; in
    // `root::refusal`, ask `show` for the root ledger; in `show_with_no_ledger`, drop `not_read`
    // or the arm of a repository with no collection; in `other_collections_holding`, drop a rank of
    // an unread file; in `unread_named`, look in `loaded.unread` only.
    #[test]
    fn a_keyless_show_needs_no_root_ledger() {
        const BROKEN: &str = "---\ntitle: [\n---\n";
        let r = Repo::new();
        // With no collection at all there is nothing to search.
        for rest in [&["show", "beta"][..], &["show", ""]] {
            let out = call(&r, Some(rest[0]), Some(rest[1]), &[], false, false);
            assert_eq!(out.code, 2, "{out:?}");
            assert!(
                out.stdout.contains("make it with: codescout box new"),
                "{out:?}"
            );
        }
        r.ledger("q");
        r.entry_with("q", "2026-11-10-alpha", "a", "open", "2026-11-10", false);
        let copied = |from: &str, to: &str| {
            let text = std::fs::read_to_string(r.path().join(from)).unwrap();
            r.write(to, &text);
        };
        copied("docs/boxes/q/q/readme.md", "docs/boxes/q/two/readme.md");
        let beta = "docs/boxes/q/two/2026-11-10-beta.md";
        copied("docs/boxes/q/q/2026-11-10-alpha.md", beta);
        let show = |words: &[&str], json| {
            call(
                &r,
                Some("show"),
                words.first().copied(),
                words.get(1..).unwrap_or_default(),
                false,
                json,
            )
        };
        let refused = |words: &[&str], reason: &str| {
            let out = show(words, false);
            assert_eq!(out.code, 2, "{words:?}: {out:?}");
            assert!(out.stdout.contains(reason), "{words:?}: {out:?}");
            assert_eq!(out.stdout.lines().count(), 1, "{words:?}: {out:?}");
            let json = show(words, true);
            assert_eq!(json.code, 2, "{words:?}: {json:?}");
            let why = parse(&json)["not_done"].to_string();
            assert!(
                why.contains(&reason.replace('"', "\\\"")),
                "{words:?}: {why}"
            );
        };

        let scoped = call(&r, Some("q/two"), Some("show"), &["beta"], false, false);
        assert_eq!(scoped.code, 0, "{scoped:?}");
        let out = show(&["beta"], false);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, format!("understood: q/two\n{}", scoped.stdout));
        let out = show(&["beta"], true);
        assert_eq!(out.code, 0, "{out:?}");
        let mut got = parse(&out);
        let understood = got.as_object_mut().unwrap().remove("understood");
        assert_eq!(understood, Some(json!("q/two")));
        let scoped = call(&r, Some("q/two"), Some("show"), &["beta"], false, true);
        assert_eq!(got, parse(&scoped));

        // Only the keyless form looks further: a collection that the call names is the one meant.
        let named = call(&r, Some("none"), Some("show"), &["beta"], false, false);
        assert_eq!(named.code, 2, "{named:?}");
        assert!(!named.stdout.contains("q/two"), "{named:?}");

        // A miss names what was searched, and a collection that could not be.
        refused(
            &["nope"],
            "this repository has no root ledger; no entry matches \"nope\" in the 2 \
             collections searched; use `codescout box find ",
        );
        r.write("docs/boxes/z/z/readme.md", BROKEN);
        refused(
            &["nope"],
            "in the 2 collections searched; not read: z/z; use ",
        );
        assert_eq!(show(&["beta"], false).code, 0);
        refused(&[], "name an entry to show");
        refused(&[""], "this repository has no root ledger; name an entry");

        // An entry file that cannot be read is no miss: its whole key wins over a longer key that
        // holds it, and a part of its name over nothing.
        r.entry_with("q", "2026-11-10-gamma-2", "g", "open", "2026-11-10", false);
        let gamma = r.path().join("docs/boxes/q/two/2026-11-10-gamma.md");
        std::fs::write(&gamma, b"\xff\xfe").unwrap();
        for wanted in ["2026-11-10-gamma", "[[2026-11-10-gamma]]"] {
            let out = show(&[wanted], false);
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.starts_with("understood: q/two\n"), "{out:?}");
            assert!(out.stdout.contains("which cannot be read"), "{out:?}");
        }
        assert!(show(&["gamma"], false).stdout.contains("understood: q/q\n"));
        std::fs::remove_file(r.path().join("docs/boxes/q/q/2026-11-10-gamma-2.md")).unwrap();
        assert!(show(&["gamma"], false)
            .stdout
            .contains("which cannot be read"));
        // The title of that file is not known, so a miss names the file as not read.
        refused(
            &["nope"],
            "in the 2 collections searched; not read: 1 entry file of q/two, z/z; use ",
        );
        std::fs::remove_file(&gamma).unwrap();
        // So is a link to nothing, also for the collection that the call names.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("nowhere.md", &gamma).unwrap();
            let scoped = call(&r, Some("q/two"), Some("show"), &["gamma"], false, false);
            for out in [scoped, show(&["gamma"], false)] {
                assert_eq!(out.code, 2, "{out:?}");
                assert!(out.stdout.contains("which cannot be read"), "{out:?}");
            }
            refused(&["nope"], "not read: 1 entry file of q/two, z/z; use ");
            std::fs::remove_file(&gamma).unwrap();
        }

        copied(beta, "docs/boxes/q/q/2026-11-10-beta.md");
        refused(
            &["beta"],
            "\"beta\" fits entries of several collections: q/q, q/two; name one",
        );

        std::fs::remove_file(r.path().join("docs/boxes/q/q/2026-11-10-beta.md")).unwrap();
        r.write("docs/boxes/runtime/runtime/readme.md", BROKEN);
        let out = show(&["beta"], false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("cannot be loaded"), "{out:?}");
    }

    #[test]
    fn find_with_no_hit_is_exit_0_and_names_what_it_searched() {
        let r = box_of_four();
        let out = find_of(&r, &["zzz"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 of 2 live entries of k hold \"zzz\" (title and body; 1 terminal and 1 archived \
             not searched: --all)\n"
        );
    }

    #[test]
    fn find_all_reaches_an_archived_entry() {
        let r = box_of_four();
        let out = find_of(&r, &["gone"]);
        assert!(!out.stdout.contains("2026-10-01-gone"), "{out:?}");
        let out = find_of(&r, &["gone", "--all"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("2026-10-01-gone  open  Gone one\n"),
            "{out:?}"
        );
        let last = out.stdout.lines().last().unwrap();
        assert!(
            last.starts_with("1 of 4 entries of k hold \"gone\""),
            "{last}"
        );
        assert!(!last.contains("not searched"), "{last}");
        // A terminal entry is reached by `--all` too.
        let out = find_of(&r, &["--all", "done"]);
        assert!(
            out.stdout.contains("2026-11-03-done  fixed  Done one"),
            "{out:?}"
        );
    }

    #[test]
    fn find_with_an_empty_text_is_not_done() {
        let r = box_of_four();
        for rest in [&[][..], &["  "][..], &["--all"][..]] {
            let out = find_of(&r, rest);
            assert_eq!(out.code, 2, "{rest:?}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{rest:?}: {out:?}");
            assert!(
                out.stdout.contains("codescout box <key> find [<text>]"),
                "{rest:?}: {out:?}"
            );
        }
        let out = call(&r, Some("k"), Some("find"), &[], false, true);
        assert_eq!(out.code, 2);
        assert_eq!(parse(&out)["done"], false);
    }

    #[test]
    fn find_ignores_a_limit_without_meaning_and_says_so() {
        let r = box_of_four();
        // The synchronous path never reaches the semantic index: `--meaning=q` is still a `--meaning`
        // call, and `run` is where it is answered.
        let out = find_of(&r, &["--meaning=retries"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("nothing is searched here"), "{out:?}");
        // A limit that no `--meaning` asks for is ignored, and the text is searched.
        for rest in [
            &["--limit", "3", "retries"][..],
            &["--limit=3", "retries"][..],
        ] {
            let out = find_of(&r, rest);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            assert!(out.stdout.contains("hold \"retries\""), "{rest:?}: {out:?}");
            assert!(
                out.stdout.contains("note: ignored --limit"),
                "{rest:?}: {out:?}"
            );
            assert!(
                out.stdout.contains("`--limit` belongs to `--meaning`"),
                "{rest:?}: {out:?}"
            );
        }
        // A leading space still makes a text that is a flag a search of that text.
        for text in [" --limit", " --limit=3"] {
            let out = find_of(&r, &[text]);
            assert_eq!(out.code, 0, "{text:?}: {out:?}");
            assert!(out.stdout.contains("hold"), "{text:?}: {out:?}");
            assert!(!out.stdout.contains("note:"), "{text:?}: {out:?}");
        }
        // Under `--json` the note is a field of the one object.
        let out = call(
            &r,
            Some("k"),
            Some("find"),
            &["--limit", "3", "x"],
            false,
            true,
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            parse(&out)["notes"][0]
                .as_str()
                .unwrap()
                .contains("ignored --limit 3"),
            "{out:?}"
        );
        // A text that merely holds the words is still searched: no flag is read in it, and the one
        // note is that of a text of several words that no entry holds.
        let out = find_of(&r, &["meaning", "limit"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("\"meaning limit\""), "{out:?}");
        assert!(!out.stdout.contains("ignored"), "{out:?}");
        assert_eq!(out.stdout.matches("note:").count(), 1, "{out:?}");
    }

    #[test]
    fn find_reads_an_entry_whose_body_is_not_utf8_as_no_match_and_counts_it() {
        // The lenient loader refuses no box for an entry file that is not UTF-8, so a file that
        // `find_in` cannot read is one that changed after the box was loaded. The file is changed
        // here between the two.
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-05-bad", "Bad", false, "needle\n");
        entry_with_body(&r, "2026-11-04-ok", "Ok", false, "needle\n");
        let loaded = load_collection_lenient(r.path(), "k").unwrap();
        let bytes = b"---\nentry_kind: f\ntitle: Bad\nstatus: open\nstatus_since: 2026-11-05\n\
                      created: 2026-11-05\n---\nneedle \xff\xfe\n"
            .to_vec();
        std::fs::write(r.path().join("docs/boxes/k/k/2026-11-05-bad.md"), bytes).unwrap();
        let opts = FindArgs {
            text: "needle".to_string(),
            ..FindArgs::default()
        };
        let (out, _) = find_in(r.path(), "k", &loaded, &opts, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("2026-11-05-bad"), "{out:?}");
        assert!(out.stdout.contains("2026-11-04-ok"), "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("1 of 2 live entries"), "{last}");
        assert!(last.contains("1 file not read"), "{last}");
        assert!(!last.contains("1 files not read"), "{last}");
    }

    /// The path of the file that `write_bad_entry` writes.
    const BAD_ENTRY: &str = "docs/boxes/k/k/2026-11-05-bad.md";

    /// An entry file of the box `k` that is not UTF-8: a whole frontmatter, then bytes that are
    /// no text.
    fn write_bad_entry(r: &Repo) {
        std::fs::write(
            r.path().join(BAD_ENTRY),
            b"---\nentry_kind: f\ntitle: Bad\nstatus: open\nstatus_since: 2026-11-05\n\
              created: 2026-11-05\n---\nneedle \xff\xfe\n",
        )
        .unwrap();
    }

    #[test]
    fn find_on_a_box_that_holds_a_file_that_is_not_utf8_reads_the_rest_and_names_the_file() {
        // The lenient loader reads the box without the file, so the file is counted in `not read`
        // with the files that changed after the load, and named with its reason.
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-04-ok", "Ok", false, "a needle\n");
        write_bad_entry(&r);
        let out = find_of(&r, &["needle"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("2026-11-04-ok"), "{out:?}");
        assert!(!out.stdout.contains("  Bad\n"), "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("1 of 1 live entries"), "{last}");
        assert!(last.contains("1 file not read"), "{last}");
        assert!(!last.contains("1 files not read"), "{last}");
        assert!(!last.contains("do not parse"), "said once: {last}");
        let named = out
            .stdout
            .lines()
            .find(|l| l.contains(BAD_ENTRY))
            .unwrap_or_else(|| panic!("the file is named: {out:?}"));
        assert!(
            named.starts_with(&format!("not read: {BAD_ENTRY}: ")),
            "{named}"
        );
        assert!(
            named.len() > BAD_ENTRY.len() + 12,
            "a reason follows: {named}"
        );

        let json = parse(&call(&r, Some("k"), Some("find"), &["needle"], false, true));
        assert_eq!(json["not_read"], 1);
        assert_eq!(json["unparsed"], serde_json::json!([]));
        assert_eq!(json["unread"].as_array().unwrap().len(), 1, "{json}");
        assert_eq!(json["unread"][0]["path"], BAD_ENTRY);
        assert!(!json["unread"][0]["reason"].as_str().unwrap().is_empty());
        assert_eq!(json["hits"].as_array().unwrap().len(), 1, "{json}");
    }

    #[test]
    fn find_counts_an_unread_file_and_a_file_that_changed_after_the_load_together() {
        let r = Repo::new();
        r.ledger("k");
        entry_with_body(&r, "2026-11-03-changed", "Changed", false, "needle\n");
        entry_with_body(&r, "2026-11-04-ok", "Ok", false, "needle\n");
        write_bad_entry(&r);
        let loaded =
            crate::librarian::lifecycle::collection::load_collection_lenient(r.path(), "k")
                .unwrap();
        std::fs::write(
            r.path().join("docs/boxes/k/k/2026-11-03-changed.md"),
            b"---\nentry_kind: f\ntitle: Changed\nstatus: open\nstatus_since: 2026-11-05\n\
              created: 2026-11-03\n---\nneedle \xff\n",
        )
        .unwrap();
        let opts = FindArgs {
            text: "needle".to_string(),
            ..FindArgs::default()
        };
        let (out, _) = find_in(r.path(), "k", &loaded, &opts, false);
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("2 files not read"), "{last}");
        assert!(out.stdout.contains(BAD_ENTRY), "{out:?}");
    }

    #[test]
    fn list_of_a_box_that_holds_a_file_that_is_not_utf8_lists_the_rest_and_names_the_file() {
        let r = box_of_four();
        write_bad_entry(&r);
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("2026-11-05-new  open  New one\n"),
            "{out:?}"
        );
        assert!(out.stdout.contains("2 live of 4 entries;"), "{out:?}");
        let tail: Vec<&str> = out.stdout.lines().rev().take(2).collect();
        assert!(tail[1].starts_with("1 file not read"), "{out:?}");
        assert!(
            tail[0].starts_with(&format!("  {BAD_ENTRY}: ")) && tail[0].len() > BAD_ENTRY.len() + 8,
            "{out:?}"
        );
        assert!(!out.stdout.contains("do not parse"), "said once: {out:?}");
        assert_eq!(
            out.stdout.matches(BAD_ENTRY).count(),
            1,
            "said once: {out:?}"
        );

        let v = parse(&call(&r, Some("k"), Some("list"), &[], false, true));
        assert_eq!(v["unparsed"], serde_json::json!([]));
        assert_eq!(v["unread"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["unread"][0]["path"], BAD_ENTRY);
        assert!(!v["unread"][0]["reason"].as_str().unwrap().is_empty());
        assert_eq!(v["entries"].as_array().unwrap().len(), 2, "{v}");
    }

    #[test]
    fn list_says_files_not_read_in_the_plural_and_keeps_the_files_that_do_not_parse() {
        let r = box_of_four();
        write_bad_entry(&r);
        std::fs::write(
            r.path().join("docs/boxes/k/k/2026-11-06-bad2.md"),
            b"---\nentry_kind: f\ntitle: Bad2\nstatus: open\nstatus_since: 2026-11-05\n\
              created: 2026-11-06\n---\n\xff\n",
        )
        .unwrap();
        r.write(
            "docs/boxes/k/k/2026-11-07-nofields.md",
            "---\nentry_kind: f\nstatus: open\n---\n",
        );
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("2 files not read"), "{out:?}");
        assert!(
            out.stdout
                .contains("1 files do not parse: codescout box k check"),
            "{out:?}"
        );
        assert!(out.stdout.contains("2026-11-06-bad2.md"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-07-nofields"), "{out:?}");
    }

    #[test]
    fn show_of_a_box_that_holds_a_file_that_is_not_utf8_shows_the_rest_and_refuses_the_file() {
        let r = box_of_four();
        write_bad_entry(&r);
        let ok = call(&r, Some("k"), Some("show"), &["new"], false, false);
        assert_eq!(ok.code, 0, "{ok:?}");
        assert!(
            ok.stdout.starts_with("2026-11-05-new  [open since"),
            "{ok:?}"
        );

        for wanted in ["2026-11-05-bad", "bad"] {
            let out = show_of(&r, &[wanted]);
            assert_eq!(out.code, 2, "{wanted}: {out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{wanted}: {out:?}");
            assert!(out.stdout.contains(BAD_ENTRY), "{wanted}: {out:?}");
            assert!(out.stdout.contains("cannot be read"), "{wanted}: {out:?}");
            assert!(
                !out.stdout.contains("no entry matches"),
                "{wanted}: {out:?}"
            );
            assert_eq!(out.stdout.lines().count(), 1, "{wanted}: {out:?}");
        }
        let json = parse(&call(&r, Some("k"), Some("show"), &["bad"], false, true));
        assert_eq!(json["done"], false);
        assert!(json["not_done"].as_str().unwrap().contains(BAD_ENTRY));

        // A text that no entry and no unread file fits is still `no entry matches`.
        let none = show_of(&r, &["zzz"]);
        assert!(none.stdout.contains("no entry matches"), "{none:?}");
    }

    #[test]
    fn show_of_a_tie_between_entries_keeps_the_tie_when_an_unread_file_fits_too() {
        // `2026-11` fits `old`, `new` and the unread `bad` by key; the two live entries tie, and
        // the refusal lists them: the unread file does not hide the ambiguity.
        let r = box_of_four();
        write_bad_entry(&r);
        let out = show_of(&r, &["2026-11"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("equally well"), "{out:?}");
        assert!(out.stdout.contains("2026-11-05-new"), "{out:?}");
        assert!(out.stdout.contains("2026-11-01-old"), "{out:?}");
        assert!(!out.stdout.contains(BAD_ENTRY), "{out:?}");
        assert!(!out.stdout.contains("cannot be read"), "{out:?}");
    }

    #[test]
    fn list_without_status_counts_terminal_and_archived_entries_apart() {
        // Two terminal entries and one archived: the two hidden numbers differ, so a swap shows.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-05-live", "Live", "open", "2026-11-05", false);
        r.entry_with("k", "2026-11-04-d1", "D1", "fixed", "2026-11-04", false);
        r.entry_with("k", "2026-11-03-d2", "D2", "fixed", "2026-11-03", false);
        r.entry_with("k", "2026-10-01-gone", "Gone", "open", "2026-10-01", true);
        let out = list_of(&r, &[]);
        assert_eq!(
            out.stdout,
            "2026-11-05-live  open  Live\n\
             1 live of 4 entries; 2 terminal and 1 archived are not shown (--all)\n"
        );
        let v = parse(&call(&r, Some("k"), Some("list"), &[], false, true));
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 2, "archived": 1})
        );
    }

    #[test]
    fn find_json_is_one_object_with_the_shape() {
        let r = box_of_four();
        entry_with_body(
            &r,
            "2026-11-06-body",
            "Body hit",
            false,
            "x\nthe NEEDLE is here\n",
        );
        r.entry_with(
            "k",
            "2026-11-07-title",
            "A needle title",
            "open",
            "2026-11-07",
            false,
        );
        let out = call(&r, Some("k"), Some("find"), &["needle"], false, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with("}\n") && out.stdout.matches('\n').count() == 1);
        assert_eq!(
            parse(&out),
            serde_json::json!({
                "shown": true,
                "key": "k",
                "text": "needle",
                "tag": null,
                "kind": [],
                "status": null,
                "hits": [
                    {"key": "2026-11-07-title", "status": "open", "title": "A needle title",
                     "kind": "f", "tags": [],
                     "path": "docs/boxes/k/k/2026-11-07-title.md",
                     "line": null, "match": "A needle title"},
                    {"key": "2026-11-06-body", "status": "open", "title": "Body hit",
                     "kind": "f", "tags": [],
                     "path": "docs/boxes/k/k/2026-11-06-body.md",
                     "line": 9, "match": "the NEEDLE is here"},
                ],
                "searched": 4,
                "not_searched": {"terminal": 1, "archived": 1},
                "not_read": 0,
                "unparsed": [],
                "unread": [],
            })
        );
    }

    /// `--json` after the first argument of a verb reaches the verb as an argument (the parser takes
    /// every token after the first value as a value), so each read verb honours it there.
    #[test]
    fn a_json_flag_after_the_arguments_of_a_read_verb_is_honoured() {
        let r = box_of_four();
        let find = call(
            &r,
            Some("k"),
            Some("find"),
            &["one", "--json"],
            false,
            false,
        );
        assert_eq!(find.code, 0, "{find:?}");
        let v = parse(&find);
        assert_eq!(v["shown"], true, "{find:?}");
        assert_eq!(v["text"], "one", "{find:?}");
        assert_eq!(v["hits"].as_array().unwrap().len(), 2, "{find:?}");

        let list = call(
            &r,
            Some("k"),
            Some("list"),
            &["--all", "--json"],
            false,
            false,
        );
        assert_eq!(list.code, 0, "{list:?}");
        let v = parse(&list);
        assert_eq!(v["shown"], true, "{list:?}");
        assert_eq!(v["entries"].as_array().unwrap().len(), 4, "{list:?}");

        let show = call(
            &r,
            Some("k"),
            Some("show"),
            &["new", "--full", "--json"],
            false,
            false,
        );
        assert_eq!(show.code, 0, "{show:?}");
        let v = parse(&show);
        assert_eq!(v["shown"], true, "{show:?}");
        assert_eq!(v["key"], "2026-11-05-new", "{show:?}");

        // A refusal keeps the shape that was asked for.
        let refused = call(
            &r,
            Some("k"),
            Some("find"),
            &["--all", "--json"],
            false,
            false,
        );
        assert_eq!(refused.code, 2, "{refused:?}");
        assert_eq!(parse(&refused)["done"], false, "{refused:?}");
    }

    #[test]
    fn without_json_takes_every_json_flag_out_and_keeps_the_rest_in_order() {
        let args: Vec<String> = ["a", "--json", "b", "--json"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            without_json(&args, false),
            (vec!["a".into(), "b".into()], true)
        );
        assert_eq!(without_json(&args[..1], false), (vec!["a".into()], false));
        assert_eq!(without_json(&args[..1], true), (vec!["a".into()], true));
    }

    #[test]
    fn find_clips_a_long_matching_line_to_120_and_names_an_unparsed_file() {
        let r = Repo::new();
        r.ledger("k");
        let line = format!("needle {}", "y".repeat(300));
        entry_with_body(&r, "2026-11-05-long", "Long", false, &format!("{line}\n"));
        r.write(
            "docs/boxes/k/k/2026-11-06-bad.md",
            "---\nentry_kind: f\nstatus: open\n---\nneedle\n",
        );
        let out = find_of(&r, &["needle"]);
        let shown = out.stdout.lines().nth(1).unwrap();
        let shown = shown.strip_prefix("  L8: ").unwrap();
        assert_eq!(shown.chars().count(), 120, "{shown:?}");
        assert!(shown.ends_with('…'), "{shown:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(
            last.contains("1 file does not parse: codescout box k check"),
            "{last}"
        );
        let json = parse(&call(&r, Some("k"), Some("find"), &["needle"], false, true));
        assert_eq!(json["hits"][0]["match"], line.as_str());
    }

    // ---- `find --meaning` ------------------------------------------------------------------

    use crate::error::RecoverableError;
    use crate::memory::intent::boxes::DocDoor;
    use serde_json::Value;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// The refusal `doc(find, semantic=…)` gives when no embedding service is configured.
    const NO_EMBEDDER: &str =
        "semantic search requires an embedding service, which is not configured";

    /// A door that answers `doc(find, semantic=…)` as the librarian does: a page of rows in rank
    /// order, each with the id, the absolute path, the title and the status of its artifact. The
    /// readme of the box and a second chunk of the best entry are among them, as a real page has
    /// them. It records every input it is given. `fails` is the refusal `doc` gives instead of a
    /// page.
    struct RankedDoor {
        root: PathBuf,
        /// `(file stem, status, title)`, best first.
        ranked: Vec<(&'static str, &'static str, &'static str)>,
        fails: Option<&'static str>,
        page_metadata: Value,
        calls: Mutex<Vec<Value>>,
    }

    impl RankedDoor {
        fn new(r: &Repo, ranked: &[(&'static str, &'static str, &'static str)]) -> RankedDoor {
            RankedDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                ranked: ranked.to_vec(),
                fails: None,
                page_metadata: json!({}),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn failing(r: &Repo, why: &'static str) -> RankedDoor {
            RankedDoor {
                fails: Some(why),
                ..RankedDoor::new(r, &[])
            }
        }

        fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }

        fn row(&self, file: &str, status: &str, title: &str) -> Value {
            let abs = self.root.join(format!("docs/boxes/k/k/{file}.md"));
            json!({
                "key": file,
                "abs_path": crate::util::fs::to_forward_slash(&abs),
                "title": title,
                "status": status,
            })
        }
    }

    #[async_trait::async_trait]
    impl DocDoor for RankedDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(input);
            if let Some(why) = self.fails {
                return Err(RecoverableError::with_hint(
                    why,
                    "Retry without the `semantic` param, or configure an embedder.",
                )
                .into());
            }
            let mut items = vec![self.row("readme", "", "L")];
            for (i, (file, status, title)) in self.ranked.iter().enumerate() {
                items.push(self.row(file, status, title));
                if i == 0 {
                    // The second chunk of the best entry: the entry is listed once, at its rank.
                    items.push(self.row(file, status, title));
                }
            }
            let mut page = self.page_metadata.clone();
            page["items"] = json!(items);
            Ok(page)
        }

        fn root(&self) -> &Path {
            &self.root
        }
    }

    /// A door whose every call is a failure of the test: the folder path never reaches it.
    struct PanicDoor {
        root: PathBuf,
    }

    #[async_trait::async_trait]
    impl DocDoor for PanicDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            panic!("the door was called: {input}");
        }

        fn root(&self) -> &Path {
            &self.root
        }
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    /// `find` of the box `k` through `door` with `args`.
    async fn found_through(door: &dyn DocDoor, args: &[&str], json: bool) -> Result<Outcome> {
        find_through(door, door.root(), "k", &strings(args), json).await
    }

    /// Every file under the box `k` with its bytes, in path order.
    fn files_of_k(r: &Repo) -> Vec<(String, Vec<u8>)> {
        let mut files = Vec::new();
        let mut dirs = vec![r.path().join("docs/boxes/k/k")];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    dirs.push(e.path());
                } else {
                    files.push((
                        e.path().display().to_string(),
                        std::fs::read(e.path()).unwrap(),
                    ));
                }
            }
        }
        files.sort();
        files
    }

    #[tokio::test]
    async fn find_meaning_ranks_through_the_door_and_prints_key_status_title() {
        let r = box_of_four();
        let before = files_of_k(&r);
        let door = RankedDoor::new(
            &r,
            &[
                ("2026-11-03-done", "fixed", "Done one"),
                ("2026-11-05-new", "open", "New one"),
                ("2026-11-01-old", "open", "Old one"),
            ],
        );
        let out = found_through(&door, &["--meaning", "how retries end"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        // One line per entry in rank order (the closed one included, once), then the scope.
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             2026-11-05-new  open  New one\n\
             2026-11-01-old  open  Old one\n\
             3 entries of k ranked for \"how retries end\" (semantic index of \
             docs/boxes/k/k; closed entries included; archived entries and other boxes \
             not searched)\n"
        );
        // One read: `doc(find)` with the query, in the box folder. Nothing is written.
        let calls = door.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0]["action"], "find", "{calls:?}");
        assert_eq!(calls[0]["semantic"], "how retries end", "{calls:?}");
        // The folder is repository-relative: the derived index compares a `rel_path` filter with
        // the repository-relative path.
        assert_eq!(
            calls[0]["filter"]["rel_path"]["contains"], "docs/boxes/k/k/",
            "{calls:?}"
        );
        assert_eq!(files_of_k(&r), before, "a query writes nothing");
    }

    #[tokio::test]
    async fn find_meaning_without_an_embedder_ranks_the_folder_and_says_no_index_answered() {
        let r = box_of_four();
        let door = RankedDoor::failing(&r, NO_EMBEDDER);
        // "one" is in the title of every entry; the longest word, "retries", is in none.
        let out = found_through(
            &door,
            &["--meaning", "how retries end one", "--limit", "2"],
            false,
        )
        .await
        .unwrap();
        // Not a refusal: the entries of the folder are ranked by their words, the closed one
        // included and at most `--limit`, and a note says that no index answered.
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains(
                "2 entries of k ranked for \"how retries end one\" (BM25 + KG fallback over \
                 docs/boxes/k/k (no semantic index answered); closed entries included"
            ),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains("more entries may match than the 2 shown"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("gone"), "archived: {out:?}");
        let note = out
            .stdout
            .lines()
            .filter_map(|l| l.strip_prefix("note: "))
            .collect::<Vec<_>>()
            .join("\n");
        for scope in [
            "\"how retries end one\" did not run, so no semantic index answered",
            NO_EMBEDDER,
            "ranked by their words",
        ] {
            assert!(note.contains(scope), "{scope:?} missing: {note}");
        }
        // Under `--json` the same note is a field of the one object.
        let out = found_through(&door, &["--meaning", "done", "--json"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(v["hits"][0]["key"], "2026-11-03-done", "{v}");
        assert_eq!(
            v["hits"][0]["path"], "docs/boxes/k/k/2026-11-03-done.md",
            "{v}"
        );
        assert!(v["notes"][0].as_str().unwrap().contains("semantic"), "{v}");
    }

    #[tokio::test]
    async fn find_without_meaning_never_calls_the_door() {
        let r = box_of_four();
        let door = PanicDoor {
            root: std::fs::canonicalize(r.path()).unwrap(),
        };
        // Each is a `find` of part 1: a plain text and `--all`, with the answer the folder path
        // gives.
        for args in [&["one"][..], &["--all", "gone"], &["new", "--json"]] {
            let out = found_through(&door, args, false).await.unwrap();
            let direct = find(r.path(), "k", &strings(args), false).unwrap();
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
            assert_eq!(out.stdout, direct.stdout, "{args:?}");
        }
        // `--limit` is a flag of `--meaning` only: without it the text is searched and a note says
        // the flag was ignored; the door is not called.
        let out = found_through(&door, &["--limit", "3", "one"], false)
            .await
            .unwrap();
        let direct = find(r.path(), "k", &strings(&["--limit", "3", "one"]), false).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, direct.stdout);
        assert!(out.stdout.contains("note: ignored --limit 3"), "{out:?}");
        // With no text left there is nothing to look for: the one refusal.
        let out = found_through(&door, &["--limit", "3"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("needs a text to look for"), "{out:?}");
    }

    #[tokio::test]
    async fn find_meaning_shows_at_most_limit_entries_and_says_more_may_match() {
        let r = box_of_four();
        let ranked = [
            ("2026-11-05-new", "open", "New one"),
            ("2026-11-01-old", "open", "Old one"),
            ("2026-11-03-done", "fixed", "Done one"),
        ];
        let door = RankedDoor::new(&r, &ranked);
        let out = found_through(&door, &["--meaning", "q", "--limit", "2"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 3, "two entries and the scope: {out:?}");
        assert!(lines[0].starts_with("2026-11-05-new  open  "), "{out:?}");
        assert!(lines[1].starts_with("2026-11-01-old  open  "), "{out:?}");
        assert!(
            lines[2].contains("more entries may match than the 2 shown: raise --limit"),
            "{out:?}"
        );
        // The default shows five: all three fit, nothing more is claimed.
        let out = found_through(&door, &["--meaning", "q"], false)
            .await
            .unwrap();
        assert_eq!(out.stdout.lines().count(), 4, "{out:?}");
        assert!(!out.stdout.contains("more entries may match"), "{out:?}");
    }

    #[tokio::test]
    async fn find_meaning_with_no_hit_is_exit_0_and_names_the_scope() {
        let r = box_of_four();
        let door = RankedDoor::new(&r, &[]);
        let out = found_through(&door, &["--meaning", "zzz"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 entries of k ranked for \"zzz\" (semantic index of docs/boxes/k/k; \
             closed entries included; archived entries and other boxes not searched; none of the \
             3 entries of the folder ranked, and an entry the index has not embedded is never \
             ranked: codescout box k find <text> reads the folder)\n"
        );
    }

    #[tokio::test]
    async fn find_meaning_json_is_one_object_with_the_shape() {
        let r = box_of_four();
        let door = RankedDoor::new(&r, &[("2026-11-03-done", "fixed", "Done one")]);
        let out = found_through(&door, &["--meaning", "q", "--json"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(v["key"], "k", "{v}");
        assert_eq!(v["meaning"], "q", "{v}");
        assert_eq!(v["limit"], 5, "{v}");
        assert_eq!(v["has_more"], false, "{v}");
        assert_eq!(
            v["hits"],
            json!([{
                "key": "2026-11-03-done",
                "status": "fixed",
                "title": "Done one",
                "path": "docs/boxes/k/k/2026-11-03-done.md",
            }]),
            "{v}"
        );
        assert!(
            v["scope"].as_str().unwrap().contains("semantic index"),
            "{v}"
        );
    }

    #[tokio::test]
    async fn find_meaning_refuses_what_it_cannot_read_and_never_calls_the_door() {
        let r = box_of_four();
        let door = PanicDoor {
            root: std::fs::canonicalize(r.path()).unwrap(),
        };
        // Only a query that is empty is refused: there is nothing to rank.
        for args in [
            &["--meaning"][..],
            &["--meaning", "  "],
            &["--meaning", "--limit", "3"],
        ] {
            let out = found_through(&door, args, false).await.unwrap();
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            let reason = out.stdout.strip_prefix("NOT DONE — ").expect(&out.stdout);
            assert_eq!(out.stdout.lines().count(), 1, "{args:?}: {out:?}");
            assert!(reason.contains("--meaning"), "{args:?}: {reason}");
            assert!(
                reason.contains("usage: codescout box <key> find"),
                "{args:?}: {reason}"
            );
        }
    }

    /// A `--meaning` call that is written in another form, or with a flag it does not use, is
    /// answered: the query the door got is the one meant, and a note says what was understood.
    #[tokio::test]
    async fn find_meaning_reads_a_call_written_another_way_and_says_what_it_understood() {
        let r = box_of_four();
        let ranked = [("2026-11-05-new", "open", "New one")];
        for (args, query, note) in [
            (&["--meaning", "q", "extra"][..], "q extra", None),
            (&["extra", "--meaning", "q"][..], "extra q", None),
            (
                &["--meaning=q"][..],
                "q",
                Some("read --meaning=q as --meaning q"),
            ),
            (&["--meaning", "--odd"][..], "--odd", None),
            (&["--meaning", "q", "--all"][..], "q", Some("ignored --all")),
            (
                &["--meaning", "q", "--limit"][..],
                "q",
                Some("`--limit` takes a whole number of at least 1 (got nothing)"),
            ),
            (
                &["--meaning", "q", "--limit", "0"][..],
                "q",
                Some("(got 0)"),
            ),
            (
                &["--meaning", "q", "--limit", "many"][..],
                "q",
                Some("(got many)"),
            ),
            (
                &["--meaning", "q", "--meaning", "r"][..],
                "q r",
                Some("`--meaning` was given more than once"),
            ),
            (
                &["--meaning", "q", "--tag", "x"][..],
                "q",
                Some("ignored --tag x"),
            ),
            (
                &["--tag", "x", "--meaning", "q"][..],
                "q",
                Some("ignored --tag x"),
            ),
        ] {
            let door = RankedDoor::new(&r, &ranked);
            let out = found_through(&door, args, false).await.unwrap();
            assert_eq!(out.code, 0, "{args:?}: {out:?}");
            assert_eq!(door.calls()[0]["semantic"], query, "{args:?}");
            match note {
                Some(note) => assert!(
                    out.stdout.contains("note: ") && out.stdout.contains(note),
                    "{args:?}: {out:?}"
                ),
                None => assert!(!out.stdout.contains("note:"), "{args:?}: {out:?}"),
            }
        }
        // Under `--json` the notes are a field of the one object.
        let door = RankedDoor::new(&r, &ranked);
        let out = found_through(&door, &["--meaning", "q", "--all", "--json"], false)
            .await
            .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert!(
            v["notes"][0].as_str().unwrap().contains("ignored --all"),
            "{v}"
        );
        // A limit that is a number sets the page.
        let door = RankedDoor::new(&r, &ranked);
        let out = found_through(&door, &["--meaning=q", "--limit=2", "--json"], false)
            .await
            .unwrap();
        assert_eq!(parse(&out)["limit"], 2, "{out:?}");
    }

    #[tokio::test]
    async fn find_meaning_of_a_box_that_does_not_exist_names_the_box_not_the_index() {
        let r = box_of_four();
        let door = RankedDoor::failing(&r, NO_EMBEDDER);
        let err = find_through(
            &door,
            door.root(),
            "nope",
            &strings(&["--meaning", "q"]),
            false,
        )
        .await
        .unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("nope"), "{text}");
        assert!(!text.contains("semantic"), "{text}");
    }

    #[test]
    fn find_meaning_on_the_synchronous_path_is_refused_and_searches_nothing() {
        let r = box_of_four();
        let out = find_of(&r, &["--meaning", "x"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("runs in `run`"), "{out:?}");
    }

    /// `git <args>` in `dir` with an identity, offline, and without the variables that redirect git.
    fn git_in(dir: &Path, args: &[&str]) {
        let mut cmd = std::process::Command::new("git");
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .arg("-C")
            .arg(dir)
            .args(args);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Commits `r` and adds a linked worktree of it: `(the worktree, the main checkout with `/`)`,
    /// both canonical.
    fn worktree_of(r: &Repo) -> (PathBuf, String) {
        git_in(r.path(), &["add", "-A"]);
        git_in(r.path(), &["commit", "-q", "-m", "first"]);
        let wt = r.path().join("wt");
        git_in(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = std::fs::canonicalize(r.path()).unwrap();
        (
            std::fs::canonicalize(&wt).unwrap(),
            crate::util::fs::to_forward_slash(&main),
        )
    }

    #[tokio::test]
    async fn find_meaning_in_a_linked_worktree_ranks_the_entries_of_the_main_checkout() {
        let r = box_of_four();
        let (wt, main) = worktree_of(&r);
        // The main checkout goes on after the worktree was made.
        r.entry_with(
            "k",
            "2026-11-09-late",
            "Late one",
            "open",
            "2026-11-09",
            false,
        );
        let mut door = RankedDoor::new(&r, &[("2026-11-09-late", "open", "Late one")]);
        door.page_metadata["semantic_coverage"] = json!({ "embedded": 3, "chunks": 3 });
        let args = strings(&["--meaning", "how retries end"]);

        let out = find_through(&door, &wt, "k", &args, false).await.unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("2026-11-09-late  open  Late one\n1 entry of k ranked"),
            "{out:?}"
        );
        assert!(
            out.stdout.contains(&format!(
                "note: the hits and the index state come from the main checkout {main}; entries \
                 that only this worktree holds are not among them\n"
            )),
            "{out:?}"
        );
        assert_eq!(out.stdout.matches("note: ").count(), 1, "{out:?}");

        // No path reads as a file of the worktree: each is absolute, in the main checkout.
        let v = parse(&find_through(&door, &wt, "k", &args, true).await.unwrap());
        assert_eq!(
            v["hits"][0]["path"],
            format!("{main}/docs/boxes/k/k/2026-11-09-late.md"),
            "{v}"
        );
        assert!(
            v["scope"]
                .as_str()
                .unwrap()
                .contains(&format!("{main}/docs/boxes/k/k")),
            "{v}"
        );
        assert!(
            v["notes"][0].as_str().unwrap().contains("main checkout"),
            "{v}"
        );

        // Asked in the main checkout, the same page keeps its relative paths and has no note.
        let v = parse(
            &find_through(&door, door.root(), "k", &args, true)
                .await
                .unwrap(),
        );
        assert_eq!(
            v["hits"][0]["path"], "docs/boxes/k/k/2026-11-09-late.md",
            "{v}"
        );
        assert_eq!(v["notes"], Value::Null, "{v}");

        // The folder path of `find` reads the worktree's own box and never calls a door.
        let door = PanicDoor { root: wt.clone() };
        let out = find_through(&door, &wt, "k", &strings(&["one"]), false)
            .await
            .unwrap();
        assert!(
            out.stdout.contains("2026-11-05-new  open  New one"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("late"), "{out:?}");
    }

    #[tokio::test]
    async fn a_worktree_whose_main_checkout_cannot_answer_ranks_its_own_entries() {
        let r = box_of_four();
        let (wt, main) = worktree_of(&r);
        std::fs::write(
            wt.join("docs/boxes/k/k/2026-11-10-mine.md"),
            "---\nentry_kind: f\ntitle: Mine about retries\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
        )
        .unwrap();
        let args = strings(&["--meaning", "how retries end"]);
        let failing = RankedDoor::failing(&r, NO_EMBEDDER);
        let mut no_vectors = RankedDoor::new(&r, &[]);
        no_vectors.page_metadata["semantic_coverage"] = json!({ "embedded": 0, "chunks": 3 });
        for (door, why) in [
            (
                failing,
                format!("did not run in the main checkout {main}, so no semantic index answered"),
            ),
            (
                no_vectors,
                format!("0 of 3 derived chunks of the main checkout {main} have vectors"),
            ),
        ] {
            let out = find_through(&door, &wt, "k", &args, false).await.unwrap();
            assert_eq!(out.code, 0, "{out:?}");
            assert!(
                out.stdout
                    .starts_with("2026-11-10-mine  open  Mine about retries\n1 entry of k ranked"),
                "{out:?}"
            );
            assert!(out.stdout.contains(&why), "{why:?} missing: {out:?}");
            assert!(!out.stdout.contains("the hits and the index"), "{out:?}");
            let v = parse(&find_through(&door, &wt, "k", &args, true).await.unwrap());
            assert_eq!(
                v["hits"][0]["path"], "docs/boxes/k/k/2026-11-10-mine.md",
                "a file of the worktree stays relative: {v}"
            );
        }
    }

    #[test]
    fn a_project_folder_of_a_worktree_maps_to_the_same_folder_of_the_main_checkout() {
        let r = box_of_four();
        r.write("sub/a.md", "# A\n");
        let (wt, main) = worktree_of(&r);
        let at = |p: &Path| main_folder(p).map(|m| crate::util::fs::to_forward_slash(&m));
        assert_eq!(at(&wt), Some(main.clone()));
        assert_eq!(at(&wt.join("sub")), Some(format!("{main}/sub")));
        assert_eq!(at(r.path()), None);
    }

    #[tokio::test]
    async fn box_semantic_index_coverage_survives_the_mcp_and_cli_routes() {
        let r = Repo::new();
        r.write(
            "docs/boxes/k/k/readme.md",
            "---\nkind: collection\ntitle: L\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
        );
        let hint = "Reindex the project with librarian(action=\"reindex\", scope=\"project\").";
        let empty_hint = "The store lost vectors; embed the missing chunks with librarian(action=\"reindex\", scope=\"project\").";
        let args = strings(&["--meaning", "retries"]);
        for (embedded, ranked, expect_hint) in [
            (0, &[][..], Some(hint)),
            (
                1,
                &[("retry-budget", "open", "Retry budget")][..],
                Some(hint),
            ),
            (3, &[][..], None),
            (3, &[][..], Some(empty_hint)),
            (1, &[][..], Some(empty_hint)),
        ] {
            let mut door = RankedDoor::new(&r, ranked);
            let coverage = json!({ "embedded": embedded, "chunks": 3 });
            door.page_metadata["semantic_coverage"] = coverage.clone();
            let mut expected_hints = json!({});
            if embedded < 3 {
                door.page_metadata["hints"]["semantic_coverage_hint"] = json!(hint);
            }
            if expect_hint == Some(empty_hint) {
                door.page_metadata["hints"]["semantic_store_empty_hint"] = json!(empty_hint);
                expected_hints["semantic_store_empty_hint"] = json!(empty_hint);
            } else if expect_hint == Some(hint) {
                expected_hints["semantic_coverage_hint"] = json!(hint);
            }
            door.page_metadata["hints"]["semantic_starved_hint"] =
                json!("Unrelated ranking detail");

            let mcp = box_query(&door, "k", "retries", 5).await.unwrap();
            assert_eq!(mcp["count"], ranked.len());
            assert_eq!(mcp["has_more"], false);
            assert_eq!(mcp["semantic_coverage"], coverage, "{mcp}");
            assert_eq!(
                mcp.get("hints"),
                expect_hint.map(|_| &expected_hints),
                "{mcp}"
            );

            let text = find_through(&door, door.root(), "k", &args, false)
                .await
                .unwrap();
            assert_eq!(text.code, 0);
            assert_eq!(
                text.stdout.contains(hint),
                expect_hint == Some(hint),
                "{text:?}"
            );
            assert_eq!(
                text.stdout.contains(empty_hint),
                expect_hint == Some(empty_hint),
                "{text:?}"
            );

            let json_out = find_through(&door, door.root(), "k", &args, true)
                .await
                .unwrap();
            assert_eq!(json_out.code, 0);
            let value: Value = serde_json::from_str(&json_out.stdout).unwrap();
            assert_eq!(value["hits"].as_array().unwrap().len(), ranked.len());
            assert_eq!(value["semantic_coverage"], coverage, "{value}");
            assert_eq!(
                value.get("hints"),
                expect_hint.map(|_| &expected_hints),
                "{value}"
            );
        }
    }

    /// A door that answers `doc(find, semantic=…)` over several boxes as [`RankedDoor`] does over
    /// one: the readme of box `a` and then the rows of `ranked`, each `(box, file stem, status,
    /// title)`, best first. It records every input; `fails` is the refusal `doc` gives instead.
    struct ManyDoor {
        root: PathBuf,
        ranked: Vec<(&'static str, &'static str, &'static str, &'static str)>,
        fails: Option<&'static str>,
        page_metadata: Value,
        calls: Mutex<Vec<Value>>,
    }

    impl ManyDoor {
        fn new(
            r: &Repo,
            ranked: &[(&'static str, &'static str, &'static str, &'static str)],
        ) -> ManyDoor {
            ManyDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                ranked: ranked.to_vec(),
                fails: None,
                page_metadata: json!({}),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn failing(r: &Repo, why: &'static str) -> ManyDoor {
            ManyDoor {
                fails: Some(why),
                ..ManyDoor::new(r, &[])
            }
        }

        fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }

        fn row(&self, bx: &str, file: &str, status: &str, title: &str) -> Value {
            let abs = self.root.join(format!("docs/boxes/{bx}/{bx}/{file}.md"));
            json!({
                "key": format!("{bx}-{file}"),
                "abs_path": crate::util::fs::to_forward_slash(&abs),
                "title": title,
                "status": status,
            })
        }
    }

    #[async_trait::async_trait]
    impl DocDoor for ManyDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(input);
            if let Some(why) = self.fails {
                return Err(RecoverableError::with_hint(why, "Retry without `semantic`.").into());
            }
            let mut items = vec![self.row("a", "readme", "", "L")];
            for (bx, file, status, title) in &self.ranked {
                items.push(self.row(bx, file, status, title));
            }
            let mut page = self.page_metadata.clone();
            page["items"] = json!(items);
            Ok(page)
        }

        fn root(&self) -> &Path {
            &self.root
        }
    }

    /// Two ledgers: `a` with the entry `A one` (open) and `b` with `B one` (closed), both about a
    /// lock wait.
    fn two_boxes() -> Repo {
        let r = Repo::new();
        r.ledger("a");
        r.ledger("b");
        r.entry_with(
            "a",
            "2026-11-05-a1",
            "A one lock",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "b",
            "2026-11-06-b1",
            "B one lock",
            "fixed",
            "2026-11-06",
            false,
        );
        r
    }

    const TWO_RANKED: [(&str, &str, &str, &str); 2] = [
        ("b", "2026-11-06-b1", "fixed", "B one lock"),
        ("a", "2026-11-05-a1", "open", "A one lock"),
    ];

    async fn found_many(door: &dyn DocDoor, args: &[&str]) -> Outcome {
        let targets = collection_targets(door.root());
        find_many_through(door, door.root(), targets, None, &strings(args), false)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn find_many_meaning_prints_box_key_status_title_and_a_scope_line() {
        let r = two_boxes();
        let door = ManyDoor::new(&r, &TWO_RANKED);

        let out = found_many(&door, &["--meaning", "lock wait"]).await;

        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "b  2026-11-06-b1  fixed  B one lock\n\
             a  2026-11-05-a1  open  A one lock\n\
             2 entries ranked for \"lock wait\" (semantic index of 2 boxes; closed entries \
             included; archived entries not searched)\n"
        );
        // One page for both boxes, the folders of each as the filter.
        let calls = door.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0]["semantic"], "lock wait", "{calls:?}");
        let branches = calls[0]["filter"]["or"].as_array().unwrap();
        assert_eq!(branches.len(), 2, "{calls:?}");
        assert_eq!(
            branches[0]["rel_path"]["contains"], "docs/boxes/a/a/",
            "{calls:?}"
        );
    }

    #[tokio::test]
    async fn find_many_meaning_json_hits_name_their_box_and_keep_the_coverage() {
        let r = two_boxes();
        let mut door = ManyDoor::new(&r, &TWO_RANKED);
        door.page_metadata["semantic_coverage"] = json!({ "embedded": 3, "chunks": 3 });
        let targets = collection_targets(r.path());

        let out = find_many_through(
            &door,
            door.root(),
            targets,
            None,
            &strings(&["--meaning", "lock wait", "--limit", "1"]),
            true,
        )
        .await
        .unwrap();

        let v = parse(&out);
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(v["meaning"], "lock wait", "{v}");
        assert_eq!(v["hits"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["hits"][0]["box"], "b", "{v}");
        assert_eq!(v["hits"][0]["key"], "2026-11-06-b1", "{v}");
        assert_eq!(v["hits"][0]["status"], "fixed", "{v}");
        assert_eq!(
            v["has_more"], true,
            "one entry past the limit came back: {v}"
        );
        assert_eq!(v["boxes_searched"], 2, "{v}");
        assert_eq!(v["semantic_coverage"]["embedded"], 3, "{v}");
        assert!(
            v["scope"]
                .as_str()
                .unwrap()
                .contains("more entries may match than the 1 shown"),
            "{v}"
        );
    }

    #[tokio::test]
    async fn find_many_meaning_without_an_embedder_ranks_every_box_by_words_and_says_so() {
        let r = two_boxes();
        let door = ManyDoor::failing(&r, NO_EMBEDDER);

        let out = found_many(&door, &["--meaning", "lock wait", "--limit", "1"]).await;

        assert_eq!(out.code, 0, "{out:?}");
        // One line per entry and at most `--limit`, never the text hits of every box.
        assert!(
            out.stdout.contains(
                "1 entry ranked for \"lock wait\" (BM25 + KG fallback over 2 boxes (no semantic \
                 index answered); closed entries included"
            ),
            "{out:?}"
        );
        assert_eq!(out.stdout.matches(" one lock").count(), 1, "{out:?}");
        let note = out
            .stdout
            .lines()
            .filter_map(|l| l.strip_prefix("note: "))
            .collect::<Vec<_>>()
            .join("\n");
        for scope in ["\"lock wait\"", "no semantic index answered", NO_EMBEDDER] {
            assert!(note.contains(scope), "{scope:?} missing: {note}");
        }
        // Without the limit the closed entry of the other box is there too.
        let out = found_many(&door, &["--meaning", "lock wait"]).await;
        for hit in [
            "a  2026-11-05-a1  open  A one lock",
            "b  2026-11-06-b1  fixed  B one lock",
        ] {
            assert!(out.stdout.contains(hit), "{hit:?} missing: {out:?}");
        }
    }

    #[tokio::test]
    async fn find_many_meaning_in_a_linked_worktree_ranks_the_boxes_of_the_main_checkout() {
        let r = two_boxes();
        let (wt, main) = worktree_of(&r);
        // A box that only the main checkout holds, and one that only the worktree holds.
        r.ledger("c");
        r.entry_with(
            "c",
            "2026-11-07-c1",
            "C one lock",
            "open",
            "2026-11-07",
            false,
        );
        for file in ["readme.md", "2026-11-05-a1.md"] {
            let text = std::fs::read_to_string(wt.join("docs/boxes/a/a").join(file)).unwrap();
            std::fs::create_dir_all(wt.join("docs/boxes/w/w")).unwrap();
            std::fs::write(wt.join("docs/boxes/w/w").join(file), text).unwrap();
        }
        let door = ManyDoor::new(&r, &[("c", "2026-11-07-c1", "open", "C one lock")]);
        let find_in_wt = |in_box: Option<&'static str>, json: bool| {
            let targets = collection_targets(&wt)
                .into_iter()
                .filter(|(_, a)| in_box.is_none_or(|b| a.box_key.as_str() == b))
                .collect();
            let (door, wt) = (&door, &wt);
            async move {
                let args = strings(&["--meaning", "lock wait"]);
                find_many_through(door, wt, targets, in_box, &args, json)
                    .await
                    .unwrap()
            }
        };

        let out = find_in_wt(None, false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("c  2026-11-07-c1  open  C one lock\n1 entry ranked"),
            "{out:?}"
        );
        assert!(
            out.stdout.contains("semantic index of 3 boxes") && !out.stdout.contains("w/w"),
            "the boxes of the main checkout: {out:?}"
        );
        assert!(
            out.stdout.contains(&format!(
                "note: the hits and the index state come from the main checkout {main};"
            )),
            "{out:?}"
        );
        let v = parse(&find_in_wt(None, true).await);
        assert_eq!(
            v["hits"][0]["path"],
            format!("{main}/docs/boxes/c/c/2026-11-07-c1.md"),
            "{v}"
        );

        // A box the main checkout does not hold is answered from the worktree, and no index is asked.
        let asked = door.calls().len();
        let out = find_in_wt(Some("w"), false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains("2026-11-05-a1  open  A one lock")
                && out.stdout.contains("no box of this query opens there"),
            "{out:?}"
        );
        assert_eq!(door.calls().len(), asked, "{out:?}");
    }

    #[tokio::test]
    async fn find_many_meaning_names_a_box_that_did_not_open_and_ranks_the_rest() {
        let r = two_boxes();
        let door = ManyDoor::new(&r, &TWO_RANKED);
        let mut targets = collection_targets(r.path());
        let ghost = crate::librarian::lifecycle::address::Address {
            box_key: crate::librarian::identity::key::Key::parse("ghost").unwrap(),
            collection: crate::librarian::lifecycle::address::CollectionPath::single(
                crate::librarian::identity::key::Key::parse("ghost").unwrap(),
            ),
        };
        targets.push(("ghost".to_string(), ghost));

        let out = find_many_through(
            &door,
            door.root(),
            targets,
            None,
            &strings(&["--meaning", "lock"]),
            false,
        )
        .await
        .unwrap();

        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("b  2026-11-06-b1  fixed"), "{out:?}");
        assert!(out.stdout.contains("not searched: ghost: "), "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert!(last.contains("1 box not searched: ghost"), "{last}");
        assert!(last.contains("semantic index of 2 boxes"), "{last}");
    }

    #[tokio::test]
    async fn find_many_meaning_of_the_collections_of_one_box_says_which_box() {
        let r = two_boxes();
        let door = ManyDoor::new(&r, &TWO_RANKED);
        let targets = collection_targets(r.path());

        let out = find_many_through(
            &door,
            door.root(),
            targets,
            Some("m"),
            &strings(&["--meaning", "lock"]),
            false,
        )
        .await
        .unwrap();

        let last = out.stdout.lines().last().unwrap();
        assert!(
            last.contains("semantic index of 2 collections of box m"),
            "{last}"
        );
    }

    /// The real `doc` tool behind the real `LibrarianDoor`, with an embedder and a derived vector
    /// store that hold every entry of two boxes: the query lists the entries of the box asked for
    /// and no entry of the other, each with its status, as `memory(box=…, query=…)` lists them.
    #[tokio::test]
    async fn find_meaning_through_the_librarian_door_ranks_the_entries_of_a_real_index() {
        use super::super::door::LibrarianDoor;
        use crate::librarian::derived_vectors::test_support::{
            InMemoryDerivedFactory, InMemoryDerivedStore,
        };
        use crate::librarian::derived_vectors::{DerivedVector, DerivedVectorStore};
        use crate::librarian::embedding::EmbeddingService;
        use crate::librarian::tools::TestToolContextBuilder;
        use crate::librarian::workspace::{Root, WorkspaceConfig};
        use crate::memory::intent::boxes::box_add;
        use std::sync::Arc;

        // One vector for every text: which entries come back is the filter's doing, not a model's.
        const VECTOR: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
        struct UnitEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for UnitEmbedder {
            fn dimensions(&self) -> usize {
                VECTOR.len()
            }
            async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| VECTOR.to_vec()).collect())
            }
        }

        let r = Repo::new();
        let root = std::fs::canonicalize(r.path()).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        for key in ["probe", "other"] {
            r.write(
                &format!("docs/boxes/{key}/{key}/readme.md"),
                "---\nkind: collection\ntitle: Box\nlifetime: ledger\nentry_kinds: [finding]\n\
                 statuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
            );
        }
        let project =
            crate::librarian::current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        // The entries are filed on an opted-in checkout (a `doc` write needs one, E7c-1); the
        // query below reads the same checkout's derived index and its vector store. Two contexts
        // over one tree: the writer's `box_add` makes the files, the reader ranks them.
        crate::librarian::derived::testkit::committed_checkout(
            &root,
            &[(
                ".gitignore",
                &format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE),
            )],
        );
        let writer = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project.clone()))
            .build();
        let writer_door = LibrarianDoor::new(&writer).unwrap();
        for (key, title) in [
            ("probe", "Retry budget runs out"),
            ("probe", "Backoff is too short"),
            ("other", "Elsewhere"),
        ] {
            box_add(&writer_door, key, "finding", title, "Body.\n", None)
                .await
                .unwrap_or_else(|e| panic!("adding {title}: {e:#}"));
        }
        // Embed every chunk of the checkout's derived index, as a derived reindex with an
        // embedder does.
        let store = Arc::new(InMemoryDerivedStore::new());
        let chunks: Vec<(String, String)> = {
            let fresh = crate::librarian::derived::reader::open_fresh(&root).unwrap();
            let mut stmt = fresh
                .conn
                .prepare("SELECT chunk_id, rel_path FROM chunk")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            rows
        };
        assert!(chunks.len() >= 3, "precondition: the index has chunks");
        let items: Vec<DerivedVector<'_>> = chunks
            .iter()
            .map(|(id, rel)| DerivedVector {
                chunk_id: id,
                rel_path: rel,
                vector: &VECTOR,
            })
            .collect();
        store.upsert(&items).await.unwrap();
        // And the markers a derived reindex records beside them, so the page reports full coverage.
        let mut markers = crate::librarian::derived::vectors::open_in(&root).unwrap();
        crate::librarian::derived::vectors::record(
            &mut markers,
            "in-memory",
            "",
            &chunks
                .iter()
                .map(|(id, _)| (id.clone(), "hash".to_string()))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        drop(markers);
        let store: Arc<dyn DerivedVectorStore> = store;
        let ctx = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(UnitEmbedder))))
            .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)))
            .build();
        let door = LibrarianDoor::new(&ctx).unwrap();

        let out = find_through(
            &door,
            door.root(),
            "probe",
            &strings(&["--meaning", "retries"]),
            false,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(
            lines.len(),
            3,
            "two entries of probe and the scope: {out:?}"
        );
        let mut hits: Vec<&str> = lines[..2].to_vec();
        hits.sort();
        assert!(
            hits[0].ends_with("-backoff-is-too-short  open  Backoff is too short"),
            "{out:?}"
        );
        assert!(
            hits[1].ends_with("-retry-budget-runs-out  open  Retry budget runs out"),
            "{out:?}"
        );
        assert!(
            lines[2].starts_with("2 entries of probe ranked for \"retries\" (semantic index of "),
            "{out:?}"
        );
        assert!(!out.stdout.contains("Elsewhere"), "{out:?}");
    }

    /// A box `k` of five entries with tags: `new` (system, harness-script), `old` (system), `done`
    /// (terminal, system), `gone` (archived, harness-script) and `plain` (no tag).
    fn tagged_box() -> Repo {
        let r = Repo::new();
        r.ledger("k");
        for (archived, name, title, status, created, tags) in [
            (
                "",
                "2026-11-05-new",
                "New one",
                "open",
                "2026-11-05",
                "[system, harness-script]",
            ),
            (
                "",
                "2026-11-01-old",
                "Old one",
                "open",
                "2026-11-01",
                "[system]",
            ),
            (
                "",
                "2026-11-03-done",
                "Done one",
                "fixed",
                "2026-11-03",
                "[system]",
            ),
            (
                "archived: 2026-10-02\n",
                "2026-10-01-gone",
                "Gone one",
                "open",
                "2026-10-01",
                "[harness-script]",
            ),
            (
                "",
                "2026-11-02-plain",
                "Plain one",
                "open",
                "2026-11-02",
                "[]",
            ),
        ] {
            r.write(
                &format!("docs/boxes/k/k/{name}.md"),
                &format!(
                    "---\nentry_kind: f\ntitle: {title}\nstatus: {status}\nstatus_since: {created}\n\
                     created: {created}\ntags: {tags}\n{archived}---\n"
                ),
            );
        }
        r
    }

    #[test]
    fn list_tag_keeps_the_entries_that_carry_the_tag_and_counts_only_theirs_as_hidden() {
        let r = tagged_box();
        for rest in [&["--tag", "harness-script"][..], &["--tag=harness-script"]] {
            let out = list_of(&r, rest);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            assert_eq!(
                out.stdout,
                "2026-11-05-new  open  New one\n\
                 2 of 5 entries have the tag harness-script; 1 archived of them not shown (--all)\n",
                "{rest:?}"
            );
        }
        let out = list_of(&r, &["--tag", "system"]);
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-01-old  open  Old one\n\
             3 of 5 entries have the tag system; 1 terminal of them not shown (--all)\n"
        );
        let out = list_of(&r, &["--all", "--tag", "system"]);
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-03-done  fixed  Done one\n\
             2026-11-01-old  open  Old one\n\
             3 of 5 entries have the tag system\n"
        );
    }

    // `find --tag T` with no text lists every entry that carries the tag, as `list --tag` does, and
    // says that no text was given. The entries show no matching line: there is no text to match.
    // With no text and no tag there is still nothing to look for.
    // mutation: `find_args` refuses a tag with no text again, or `first_matching_line` takes an empty
    // text for a match and shows the first line of each entry.
    #[test]
    fn find_with_a_tag_and_no_text_lists_the_entries_that_carry_the_tag() {
        let r = tagged_box();
        // A body with a line: an empty text would match it, if the search did not skip the line.
        r.write(
            "docs/boxes/k/k/2026-11-05-new.md",
            "---\nentry_kind: f\ntitle: New one\nstatus: open\nstatus_since: 2026-11-05\n\
             created: 2026-11-05\ntags: [system, harness-script]\n---\nA body line.\n",
        );
        let out = find(r.path(), "k", &strings(&["--tag", "system"]), false).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines[0], "2026-11-05-new  open  New one", "{out:?}");
        assert_eq!(lines[1], "2026-11-01-old  open  Old one", "{out:?}");
        assert!(!out.stdout.contains("  L"), "no matching line: {out:?}");
        assert!(
            lines[2].starts_with("2 of 2 live entries of k carry the tag ("),
            "{out:?}"
        );
        assert!(lines[2].contains("tag system"), "{out:?}");
        assert!(
            out.stdout
                .contains("note: no text given: every entry that carries the tag is listed"),
            "{out:?}"
        );
        // No text and no tag: nothing to look for.
        let out = find(r.path(), "k", &strings(&["--all"]), false).unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("needs a text to look for"), "{out:?}");
    }

    #[test]
    fn list_tag_that_no_entry_carries_names_the_tag_the_scope_and_the_tags_in_use() {
        let r = tagged_box();
        let out = list_of(&r, &["--tag", "nope"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with(
                "no entry has the tag nope among the 3 entries searched; \
                 tags in use: harness-script, system\n"
            ),
            "{out:?}"
        );
        let out = list_of(&r, &["--status", "open", "--tag", "nope"]);
        assert!(
            out.stdout.starts_with(
                "no entry has the status open and the tag nope among the 4 entries searched; \
                 tags in use: harness-script, system\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn list_tag_combines_with_status_and_a_box_without_tags_says_so() {
        let r = tagged_box();
        let out = list_of(&r, &["--status", "fixed", "--tag", "system"]);
        assert!(
            out.stdout.starts_with("2026-11-03-done  fixed  Done one\n"),
            "{out:?}"
        );
        let r = box_of_four();
        let out = list_of(&r, &["--tag", "x"]);
        assert!(
            out.stdout.starts_with(
                "no entry has the tag x among the 2 entries searched; no entry carries a tag\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn list_tag_without_a_word_is_ignored_and_says_so() {
        let r = tagged_box();
        for rest in [&["--tag"][..], &["--tag="], &["--tag", ""]] {
            let out = list_of(&r, rest);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            assert!(
                out.stdout
                    .contains("note: `--tag` had no tag word; ignored"),
                "{rest:?}: {out:?}"
            );
        }
        let out = list_of(&r, &["--tag", "a", "--tag", "b"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("`--tag` was given twice; used the last, b, and not a"),
            "{out:?}"
        );
    }

    #[test]
    fn list_json_carries_the_tags_of_each_entry_and_the_tag_asked_for() {
        let r = tagged_box();
        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--tag", "harness-script"],
            false,
            true,
        );
        let v = parse(&out);
        assert_eq!(v["tag"], "harness-script");
        assert_eq!(v["entries"][0]["tags"], json!(["system", "harness-script"]));
        let v = parse(&list_of(&r, &["--json"]));
        assert!(v["tag"].is_null(), "{v}");
    }

    #[test]
    fn find_tag_searches_only_the_entries_that_carry_it() {
        let r = tagged_box();
        let last = "1 of 1 live entries of k hold \"one\" \
                    (title and body; tag harness-script; 0 terminal and 1 archived not searched: --all)\n";
        for rest in [
            &["one", "--tag", "harness-script"][..],
            &["--tag", "harness-script", "one"],
            &["one", "--tag=harness-script"],
        ] {
            let out = find_of(&r, rest);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            assert_eq!(
                out.stdout,
                format!("2026-11-05-new  open  New one\n{last}"),
                "{rest:?}"
            );
        }
    }

    #[test]
    fn find_tag_that_no_entry_carries_names_the_tag_and_the_tags_in_use() {
        let r = tagged_box();
        let out = find_of(&r, &["one", "--tag", "nope"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains(
                "0 of 0 live entries of k hold \"one\" (title and body; tag nope; \
                 no entry has the tag; tags in use: harness-script, system"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn find_tag_without_a_word_is_ignored_and_without_text_or_tag_is_refused() {
        let r = tagged_box();
        // A `--tag` with no word is ignored, and the text is searched.
        for rest in [&["one", "--tag"][..], &["one", "--tag="]] {
            let out = find_of(&r, rest);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            assert!(
                out.stdout
                    .contains("note: `--tag` had no tag word; ignored"),
                "{rest:?}: {out:?}"
            );
        }
        // Neither a text nor a tag leaves nothing to look for: the one refusal.
        let out = find_of(&r, &["--all"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("`find` needs a text"), "{out:?}");
        assert!(
            out.stdout.contains("usage: codescout box <key> find"),
            "{out:?}"
        );
        // Two tags: the last is used, and a note says so.
        let out = find_of(&r, &["one", "--tag", "system", "--tag", "other"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("`--tag` was given twice; used the last, other"),
            "{out:?}"
        );
    }

    #[test]
    fn find_json_names_the_tag_asked_for() {
        let r = tagged_box();
        let out = call(
            &r,
            Some("k"),
            Some("find"),
            &["one", "--tag", "system"],
            false,
            true,
        );
        let v = parse(&out);
        assert_eq!(v["tag"], "system");
        assert!(parse(&find_of(&r, &["one", "--json"]))["tag"].is_null());
    }

    /// The box `a` (kinds decision and bug) and the box `b` (kinds bug and lesson), each with
    /// entries of those kinds; `b` declares the status `fixed` as terminal, `a` does not.
    fn kinds_boxes() -> Repo {
        let r = Repo::new();
        for (key, kinds, statuses) in [
            ("a", "decision, bug", "open: open, dropped: terminal"),
            ("b", "bug, lesson", "open: open, fixed: terminal"),
        ] {
            r.write(
                &format!("docs/boxes/{key}/{key}/readme.md"),
                &format!(
                    "---\ntitle: {key}\nlifetime: ledger\nentry_kinds: [{kinds}]\nstatuses: {{{statuses}}}\ninitial_status: open\n---\nThe readme body.\n"
                ),
            );
        }
        for (key, name, kind, title, status, tags) in [
            (
                "a",
                "2026-11-05-keep-wal",
                "decision",
                "Keep the WAL",
                "open",
                "[retrieval]",
            ),
            (
                "a",
                "2026-11-04-old-lock",
                "bug",
                "Old lock",
                "open",
                "[retrieval]",
            ),
            (
                "b",
                "2026-11-06-xlsx-off",
                "lesson",
                "Xlsx lane is off",
                "open",
                "[retrieval]",
            ),
            (
                "b",
                "2026-11-03-stale-index",
                "bug",
                "Stale index",
                "fixed",
                "[retrieval]",
            ),
            (
                "b",
                "2026-11-02-gen-bug",
                "bug",
                "Generation bug",
                "open",
                "[generation]",
            ),
        ] {
            r.write(
                &format!("docs/boxes/{key}/{key}/{name}.md"),
                &format!(
                    "---\nentry_kind: {kind}\ntitle: {title}\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\ntags: {tags}\n---\nBody.\n"
                ),
            );
        }
        r
    }

    // `find --kind K --tag T` with no text and no box key lists the entries of that kind and tag in
    // every box, and each line names its kind. mutation: `has_kind` always answers true, or the
    // kind column is dropped from `find_over`.
    #[test]
    fn find_by_kind_and_tag_spans_every_box_and_names_the_kind() {
        let r = kinds_boxes();
        let out = find_all_of(&r, &["--kind", "decision", "--tag", "retrieval"], false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(
            lines[0], "a  2026-11-05-keep-wal  decision  open  Keep the WAL",
            "{out:?}"
        );
        assert!(lines[1].starts_with("1 of "), "{out:?}");
        assert!(lines[1].contains("match the filter"), "{out:?}");
        assert!(lines[1].contains("kind decision"), "{out:?}");
        assert!(out.stdout.contains("note: no text given"), "{out:?}");
    }

    // A kind list is split at commas, a repeated flag adds kinds, and the kind compares without case.
    #[test]
    fn find_kind_takes_a_list_and_ignores_case() {
        let r = kinds_boxes();
        for rest in [
            &["--kind", "Decision,lesson", "--tag", "retrieval"][..],
            &["--kind=decision", "--kind", "LESSON", "--tag", "retrieval"],
        ] {
            let out = find_all_of(&r, rest, false);
            let hits: Vec<&str> = out
                .stdout
                .lines()
                .filter(|l| l.starts_with("a  ") || l.starts_with("b  "))
                .collect();
            assert_eq!(hits.len(), 2, "{rest:?}: {out:?}");
            assert!(
                out.stdout.contains("2026-11-05-keep-wal"),
                "{rest:?}: {out:?}"
            );
            assert!(
                out.stdout.contains("2026-11-06-xlsx-off"),
                "{rest:?}: {out:?}"
            );
        }
    }

    // A status asked for by name reaches the terminal entries of the boxes that declare it; a box that
    // does not declare it holds none. Without a status, a terminal entry is not searched.
    // mutation: `find_in` drops the status filter, or reads a terminal entry as not searched.
    #[test]
    fn find_status_reads_the_word_per_box_and_reaches_terminal_entries() {
        let r = kinds_boxes();
        let out = find_all_of(&r, &["--kind", "bug", "--status", "fixed"], false);
        assert!(
            out.stdout
                .contains("b  2026-11-03-stale-index  bug  fixed  Stale index"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("2026-11-04-old-lock"), "{out:?}");
        assert!(!out.stdout.contains("2026-11-02-gen-bug"), "{out:?}");
        let out = find_all_of(&r, &["--kind", "bug"], false);
        assert!(
            !out.stdout.contains("2026-11-03-stale-index"),
            "terminal stays hidden: {out:?}"
        );
        let out = find_all_of(&r, &["--kind", "bug", "--status", "open", "--json"], true);
        let v = parse(&out);
        let keys: Vec<&str> = v["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys.len(), 2, "{v}");
        assert_eq!(v["hits"][0]["kind"], "bug", "{v}");
        assert_eq!(v["kind"], json!(["bug"]), "{v}");
    }

    // `list` in a box keeps the entries of a kind, and a keyless `list` with a filter is a `find`
    // over every box. mutation: `list_in` ignores `--kind`, or the keyless route is removed.
    #[test]
    fn list_kind_filters_one_box_and_a_keyless_list_with_a_filter_reads_every_box() {
        let r = kinds_boxes();
        let out = call(
            &r,
            Some("b"),
            Some("list"),
            &["--kind", "lesson"],
            false,
            false,
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("2026-11-06-xlsx-off  open  Xlsx lane is off\n"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("gen-bug"), "{out:?}");
        let out = call(
            &r,
            Some("b"),
            Some("list"),
            &["--kind", "decision"],
            false,
            false,
        );
        assert!(
            out.stdout.contains("no entry has the kind decision"),
            "{out:?}"
        );
        let out = call(
            &r,
            Some("list"),
            Some("--kind"),
            &["decision", "--tag", "retrieval"],
            false,
            false,
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .contains("a  2026-11-05-keep-wal  decision  open  Keep the WAL"),
            "{out:?}"
        );
        assert!(
            out.stdout.contains(
                "note: read `list` with a filter and no box key as `find` over every box"
            ),
            "{out:?}"
        );
    }

    // A search by meaning names the filters it ignores.
    #[test]
    fn meaning_ignores_kind_and_status_and_says_so() {
        let (_, notes) = meaning_args(&strings(&[
            "--meaning",
            "q",
            "--kind",
            "bug",
            "--status=open",
        ]))
        .unwrap()
        .unwrap();
        assert!(
            notes.iter().any(|n| n.contains("ignored --kind bug")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("ignored --status=open")),
            "{notes:?}"
        );
    }

    // mutation: a second note replaces the `notes` the answer already has.
    #[test]
    fn notes_of_one_call_add_up_in_json() {
        let first = with_notes(
            Outcome {
                code: 0,
                stdout: "{\"done\":true}\n".to_string(),
            },
            &["one".to_string()],
            true,
        );
        let both = with_notes(first, &["two".to_string()], true);
        let value: serde_json::Value = serde_json::from_str(&both.stdout).unwrap();
        assert_eq!(value["notes"], json!(["one", "two"]), "{value}");
    }

    #[test]
    fn list_ready_evaluates_cross_box_dag_fanout_and_routes_without_root_ledger() {
        // An uninitialized repository with zero collections returns exit 2 `not_shown` writing 0 files.
        let empty = Repo::new();
        let out_empty = call(&empty, Some("list"), Some("--ready"), &[], false, true);
        assert_eq!(out_empty.code, 2, "{out_empty:?}");
        let v_empty = parse(&out_empty);
        assert_eq!(v_empty["shown"], false, "{v_empty}");
        assert!(
            v_empty["not_shown"]
                .as_str()
                .unwrap_or_default()
                .contains("no boxes"),
            "{v_empty}"
        );
        assert!(!empty.path().join(".codescout").exists());
        assert!(!empty.path().join("docs/boxes").exists());

        // Multi-collection repo WITHOUT `runtime/runtime`: `knowledge/adr` (settled ADRs),
        // `quality/bugs` (ranked by `severity`), and `work/tasks` + `work/backlog` (two collections in box `work`).
        let r = Repo::new();
        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r.write(
            "docs/boxes/quality/bugs/readme.md",
            "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\nrank: [severity]\n---\nBugs.\n",
        );
        r.write(
            "docs/boxes/work/tasks/readme.md",
            "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n",
        );
        r.write(
            "docs/boxes/work/backlog/readme.md",
            "---\ntitle: Backlog\nlifetime: ledger\ntype: task\n---\nBacklog.\n",
        );

        // In-force ADR: satisfies dependents, NOT itself an unstarted work item in `list --ready`.
        r.write(
            "docs/boxes/knowledge/adr/2026-12-01-adr-schema.md",
            "---\nentry_kind: decision\ntitle: Schema ADR\nstatus: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nAccepted.\n",
        );
        // Proposed ADR: not yet settled, open & ready!
        r.write(
            "docs/boxes/knowledge/adr/2026-12-02-adr-proposal.md",
            "---\nentry_kind: decision\ntitle: Proposed ADR\nstatus: proposed\nstatus_since: 2026-12-02\ncreated: 2026-12-02\nrevisit_when: review\n---\nProposed.\n",
        );

        // Bugs:
        // - `bug-high`: severity high, unblocks 0 -> still beats `bug-low-fanout` inside `quality/bugs` because severity comes before `unblocks` tie-breaker!
        // - `bug-low-fanout`: severity low, blocks `task-mid` which blocks `backlog-leaf` -> transitive `unblocks == 2`!
        // - `bug-low-solo`: severity low, newer than `bug-low-fanout`, unblocks 0 -> sorts AFTER `bug-low-fanout`!
        // - `bug-dropped`: closed wontfix (`abandoned`).
        r.write(
            "docs/boxes/quality/bugs/2026-12-01-bug-high.md",
            "---\nentry_kind: bug\ntitle: High solo bug\nstatus: open\nstatus_since: 2026-12-01\ncreated: 2026-12-01\nseverity: high\n---\nUrgent.\n",
        );
        r.write(
            "docs/boxes/quality/bugs/2026-12-01-bug-low-fanout.md",
            "---\nentry_kind: bug\ntitle: Low fanout bug\nstatus: open\nstatus_since: 2026-12-01\ncreated: 2026-12-01\nseverity: low\n---\n**Blocks:** [[2026-12-03-task-mid]]\n",
        );
        r.write(
            "docs/boxes/quality/bugs/2026-12-05-bug-low-solo.md",
            "---\nentry_kind: bug\ntitle: Low solo bug\nstatus: open\nstatus_since: 2026-12-05\ncreated: 2026-12-05\nseverity: low\n---\nSolo.\n",
        );
        r.write(
            "docs/boxes/quality/bugs/2026-12-01-bug-wontfix.md",
            "---\nentry_kind: bug\ntitle: Wontfix bug\nstatus: wontfix\nstatus_since: 2026-12-02\ncreated: 2026-12-01\nclosed: 2026-12-02\n---\nClosed.\n",
        );

        // Tasks:
        // - `task-done-archived`: archived `done` -> still satisfies `task-after-done`!
        // - `task-after-done`: depends on `adr-schema` (accepted) and `task-done-archived` (archived done) -> READY!
        // - `task-mid`: blocked by `bug-low-fanout` -> waiting on dependencies.
        // - `task-abandoned-dep`: depends on `bug-wontfix` -> blocked by abandoned dependency.
        // - `task-taken`: status `taken` -> NOT ready.
        // - `task-blocked`: status `blocked` -> NOT ready.
        r.write(
            "docs/boxes/work/tasks/2026-12-01-task-done-archived.md",
            "---\nentry_kind: task\ntitle: Done archived\nstatus: done\nstatus_since: 2026-12-01\ncreated: 2026-12-01\nclosed: 2026-12-01\narchived: 2026-12-02\n---\nDone.\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-04-task-after-done.md",
            "---\nentry_kind: task\ntitle: Ready after done and ADR\nstatus: open\nstatus_since: 2026-12-04\ncreated: 2026-12-04\n---\n**Depends on:** [[2026-12-01-adr-schema]], [[2026-12-01-task-done-archived]]\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-03-task-mid.md",
            "---\nentry_kind: task\ntitle: Mid task\nstatus: open\nstatus_since: 2026-12-03\ncreated: 2026-12-03\n---\nWaiting.\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-03-task-abandoned-dep.md",
            "---\nentry_kind: task\ntitle: Abandoned waiter\nstatus: open\nstatus_since: 2026-12-03\ncreated: 2026-12-03\n---\n**Depends on:** [[2026-12-01-bug-wontfix]]\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-03-task-taken.md",
            "---\nentry_kind: task\ntitle: Claimed task\nstatus: taken\nstatus_since: 2026-12-03\ncreated: 2026-12-03\n---\nTaken.\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-03-task-blocked.md",
            "---\nentry_kind: task\ntitle: External wait\nstatus: blocked\nstatus_since: 2026-12-03\ncreated: 2026-12-03\nrevisit_when: upstream release\n---\nBlocked.\n",
        );
        // Backlog:
        // - `backlog-leaf`: depends on `task-mid` (transitive chain `backlog-leaf -> task-mid -> bug-low-fanout`).
        r.write(
            "docs/boxes/work/backlog/2026-12-05-backlog-leaf.md",
            "---\nentry_kind: task\ntitle: Backlog leaf\nstatus: open\nstatus_since: 2026-12-05\ncreated: 2026-12-05\n---\n**Depends on:** [[2026-12-03-task-mid]]\n",
        );

        // 1. Single ranked collection `quality/bugs list --ready`: severity `high` stays ahead of `low`,
        //    and within `low`, `bug-low-fanout` (`unblocks 2`) ranks ahead of newer `bug-low-solo` (`unblocks 0`).
        let bugs_txt = call(
            &r,
            Some("quality/bugs"),
            Some("list"),
            &["--ready"],
            false,
            false,
        );
        assert_eq!(bugs_txt.code, 0, "{bugs_txt:?}");
        assert!(
            bugs_txt.stdout.contains("(unblocks 2)"),
            "{}",
            bugs_txt.stdout
        );
        assert!(
            bugs_txt.stdout.contains("3 of 4 entries are ready"),
            "{}",
            bugs_txt.stdout
        );
        let bugs_json = parse(&call(
            &r,
            Some("quality/bugs"),
            Some("list"),
            &["--ready"],
            false,
            true,
        ));
        assert_eq!(bugs_json["ready"], true, "{bugs_json}");
        let bug_keys: Vec<&str> = bugs_json["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            bug_keys,
            [
                "2026-12-01-bug-high",
                "2026-12-01-bug-low-fanout",
                "2026-12-05-bug-low-solo"
            ]
        );
        assert_eq!(bugs_json["entries"][1]["unblocks"], 2);

        // 2. Negative result on `work/backlog list --ready`: 0 ready, names `1 waiting on dependencies`.
        let backlog_txt = call(
            &r,
            Some("work/backlog"),
            Some("list"),
            &["--ready"],
            false,
            false,
        );
        assert_eq!(backlog_txt.code, 0, "{backlog_txt:?}");
        assert!(
            backlog_txt.stdout.contains(
                "no entry is ready among the 1 live entries searched (1 waiting on dependencies)"
            ),
            "{}",
            backlog_txt.stdout
        );

        // 3. Multi-collection box `work list --ready` runs across both `work/backlog` and `work/tasks`.
        let work_json = parse(&call(
            &r,
            Some("work"),
            Some("list"),
            &["--ready"],
            false,
            true,
        ));
        assert_eq!(work_json["shown"], true, "{work_json}");
        let colls = work_json["collections"].as_array().unwrap();
        assert_eq!(colls.len(), 2, "{work_json}");

        // 4. Keyless `codescout box list --ready` sweeps every collection without `runtime/runtime`,
        //    excludes in-force `adr-schema`, includes `proposed` `adr-proposal`, and ranks `bug-low-fanout`
        //    (`unblocks: 2`) first globally!
        let root_ready_json = parse(&call(&r, Some("list"), Some("--ready"), &[], false, true));
        assert_eq!(root_ready_json["ready"], true, "{root_ready_json}");
        assert_eq!(root_ready_json["boxes_searched"], 4, "{root_ready_json}");
        let root_keys: Vec<&str> = root_ready_json["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            root_keys[0], "2026-12-01-bug-low-fanout",
            "{root_ready_json}"
        );
        assert!(root_keys.contains(&"2026-12-04-task-after-done"));
        assert!(
            !root_keys.contains(&"2026-12-02-adr-proposal"),
            "deferred `proposed` ADR awaiting ruling must not appear in ready work queue: {root_keys:?}"
        );
        assert!(
            !root_keys.contains(&"2026-12-01-adr-schema"),
            "in-force settled ADR must not appear as unstarted work: {root_keys:?}"
        );
        assert_eq!(
            root_ready_json["non_ready"],
            json!({
                "waiting_on_dependencies": 2,
                "dependency_abandoned": 1,
                "taken": 1,
                "blocked": 1,
            })
        );
    }

    #[test]
    fn show_enriches_1_hop_edges_dag_conflicts_and_suspect_while_omitting_when_empty_or_section() {
        let r = Repo::new();
        r.write("src/engine.rs", "pub fn run() -> u32 {\n    1\n}\n");
        let target =
            crate::librarian::lifecycle::anchor::parse_target("src/engine.rs#run").unwrap();
        let src =
            crate::librarian::lifecycle::anchor::Source::new("pub fn run() -> u32 {\n    1\n}\n");
        let hash = crate::librarian::lifecycle::anchor::hash_text(&src.cut(&target).unwrap());

        let anchor_line = crate::librarian::lifecycle::anchor::Anchor { target, hash }.render();

        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r.write(
            "docs/boxes/work/tasks/readme.md",
            "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n",
        );
        // Root ADR anchored on `src/engine.rs#run`, plus an active conflicting ADR.
        r.write(
            "docs/boxes/knowledge/adr/2026-12-01-adr-root.md",
            &format!(
                "---\nentry_kind: decision\ntitle: Root ADR\nstatus: accepted\nstatus_since: 2026-12-01\n\
                 created: 2026-12-01\nanchors:\n  - {anchor_line}\n---\n## Decision\n\nUse run.\n"
            ),
        );
        r.write(
            "docs/boxes/knowledge/adr/2026-12-02-adr-rival.md",
            "---\nentry_kind: decision\ntitle: Rival ADR\nstatus: accepted\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\n**Conflicts with:** [[2026-12-01-adr-root]]\n",
        );
        // Task implementing `adr-root` and waiting on `task-prereq`, plus a plain isolated task.
        r.write(
            "docs/boxes/work/tasks/2026-12-03-task-prereq.md",
            "---\nentry_kind: task\ntitle: Prereq\nstatus: open\nstatus_since: 2026-12-03\ncreated: 2026-12-03\n---\n## Now\n\nFirst.\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-04-task-child.md",
            "---\nentry_kind: task\ntitle: Child\nstatus: open\nstatus_since: 2026-12-04\ncreated: 2026-12-04\n---\n## Now\n\nWorking.\n\n## Details\n\n**Implements:** [[2026-12-01-adr-root]]\n**Depends on:** [[2026-12-03-task-prereq]]\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-05-task-isolated.md",
            "---\nentry_kind: task\ntitle: Isolated\nstatus: open\nstatus_since: 2026-12-05\ncreated: 2026-12-05\n---\n## Now\n\nNo edges at all.\n",
        );

        // Mutate `src/engine.rs#run` so `adr-root` becomes directly SUSPECT and `task-child` becomes transitively SUSPECT!
        r.write("src/engine.rs", "pub fn run() -> u32 {\n    99\n}\n");

        // 1. Plain isolated entry omits `Edges:` completely in text mode (Iron Law D).
        let iso_txt = call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-05-task-isolated"],
            false,
            false,
        );
        assert_eq!(iso_txt.code, 0);
        assert!(!iso_txt.stdout.contains("Edges:"), "{}", iso_txt.stdout);

        // 2. `show adr-root`: shows symmetric `conflicts_with <->`, incoming `<- implements`, `CONFLICT:`, and direct `SUSPECT:`.
        let adr_txt = call(
            &r,
            Some("knowledge/adr"),
            Some("show"),
            &["2026-12-01-adr-root"],
            false,
            false,
        );
        assert_eq!(adr_txt.code, 0);
        assert!(adr_txt.stdout.contains("\nEdges:\n"), "{}", adr_txt.stdout);
        assert!(
            adr_txt
                .stdout
                .contains("conflicts_with <-> [[2026-12-02-adr-rival]] (accepted)"),
            "{}",
            adr_txt.stdout
        );
        assert!(
            adr_txt
                .stdout
                .contains("<- implements [[2026-12-04-task-child]] (open)"),
            "{}",
            adr_txt.stdout
        );
        assert!(
            adr_txt
                .stdout
                .contains("CONFLICT: [[2026-12-02-adr-rival]] (accepted)"),
            "{}",
            adr_txt.stdout
        );
        assert!(
            adr_txt
                .stdout
                .contains("SUSPECT: anchor src/engine.rs#run changed"),
            "{}",
            adr_txt.stdout
        );

        // 3. `show task-child`: shows outgoing `depends_on ->`, `implements ->`, `dag: waiting_on`, and transitive `SUSPECT:`.
        let child_txt = call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-04-task-child"],
            false,
            false,
        );
        assert_eq!(child_txt.code, 0);
        assert!(
            child_txt
                .stdout
                .contains("dag: waiting_on [[2026-12-03-task-prereq]] (open)"),
            "{}",
            child_txt.stdout
        );
        assert!(
            child_txt
                .stdout
                .contains("SUSPECT: implements [[2026-12-01-adr-root]], which is suspect"),
            "{}",
            child_txt.stdout
        );

        // 4. `--section Now` omits `Edges:` in text mode even when edges exist.
        let child_sec = call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-04-task-child", "--section", "Now"],
            false,
            false,
        );
        assert_eq!(child_sec.code, 0);
        assert!(!child_sec.stdout.contains("Edges:"), "{}", child_sec.stdout);

        // 5. `show --json` populates deterministic `edges` object.
        let child_json = parse(&call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-04-task-child"],
            false,
            true,
        ));
        assert_eq!(child_json["edges"]["ready"], false, "{child_json}");
        assert_eq!(
            child_json["edges"]["waiting_on"],
            json!([{"key": "2026-12-03-task-prereq", "status": "open"}])
        );
        assert_eq!(child_json["edges"]["outgoing"].as_array().unwrap().len(), 2);
        assert_eq!(child_json["edges"]["suspect"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn find_matches_hyphenated_compounds_and_ranks_adrs_above_alphabetical_log_boxes() {
        let r = Repo::new();
        r.write(
            "docs/boxes/codescout/recon/readme.md",
            "---\ntitle: Recon\nlifetime: ledger\nentry_kinds: [recon]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nRecon.\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r.write(
            "docs/boxes/codescout/recon/2026-12-10-log.md",
            "---\nentry_kind: recon\ntitle: Session sweep\nstatus: open\nstatus_since: 2026-12-10\ncreated: 2026-12-10\n---\nChecked sqlite-vec latency during sweep.\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/2026-12-01-adr-sqlite-vec.md",
            "---\nentry_kind: decision\ntitle: Keep sqlite-vec for local search\nstatus: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nWe keep sqlite-vec.\n",
        );

        // Multi-word query `"sqlite vec"` matches `"sqlite-vec"` as a contiguous compound without
        // needing `read_by_word` note, and ranks `knowledge/adr` #1 ahead of `codescout/recon`!
        let v = parse(&find_all_of(&r, &["sqlite", "vec"], true));
        let hits = v["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 2, "{v}");
        assert_eq!(hits[0]["key"], "2026-12-01-adr-sqlite-vec", "{v}");
        assert!(
            v.get("notes").is_none(),
            "compound match should not need fallback note: {v}"
        );
    }

    #[test]
    fn list_ready_and_show_handle_in_force_open_laws_shared_stems_cycles_inverse_missing_and_flags()
    {
        let r = Repo::new();
        r.write(
            "docs/boxes/knowledge/laws/readme.md",
            "---\ntitle: Laws\nlifetime: ledger\nentry_kinds: [law]\nanchored_kinds: [law]\njudged_kinds: [law]\n\
             statuses: {new: open, proposed: deferred, retired: terminal}\ninitial_status: new\n---\nLaws.\n",
        );
        r.write(
            "docs/boxes/work/tasks/readme.md",
            "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n",
        );
        // 1. Live in-force `new` (`StatusClass::Open`) judged law satisfies `depends_on`!
        r.write(
            "docs/boxes/knowledge/laws/2026-12-01-law-read-door.md",
            "---\nentry_kind: law\ntitle: Read door law\nstatus: new\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nRead through ReadDoor.\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-02-task-on-law.md",
            "---\nentry_kind: task\ntitle: Task resting on new law\nstatus: open\nstatus_since: 2026-12-02\ncreated: 2026-12-02\ntags: [core]\n---\n**Depends on:** [[2026-12-01-law-read-door]]\n",
        );
        // 2. Shared filename stem (`has_key == false`) with `docs/superpowers/plans/<stem>.md`:
        //    the blocked task MUST remain excluded from `list --ready` and render its `Edges:` in `show`!
        r.write(
            "docs/superpowers/plans/2026-12-03-shared-stem.md",
            "# Plan sharing stem\n\nPlan text.\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-03-prereq-open.md",
            "---\nentry_kind: task\ntitle: Open prerequisite\nstatus: open\nstatus_since: 2026-12-03\ncreated: 2026-12-03\ntags: [core]\n---\n**Blocks:** [[missing-downstream-task]]\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-03-shared-stem.md",
            "---\nentry_kind: task\ntitle: Shared stem blocked task\nstatus: open\nstatus_since: 2026-12-03\ncreated: 2026-12-03\ntags: [core]\n---\n**Depends on:** [[2026-12-03-prereq-open]]\n",
        );
        // 3. Cyclic pair (`cyc-1` <-> `cyc-2`) renders `dag: cycle` and `"in_cycle": true`.
        r.write(
            "docs/boxes/work/tasks/2026-12-04-cyc-1.md",
            "---\nentry_kind: task\ntitle: Cyclic 1\nstatus: open\nstatus_since: 2026-12-04\ncreated: 2026-12-04\n---\n**Depends on:** [[2026-12-04-cyc-2]]\n",
        );
        r.write(
            "docs/boxes/work/tasks/2026-12-04-cyc-2.md",
            "---\nentry_kind: task\ntitle: Cyclic 2\nstatus: done\nstatus_since: 2026-12-04\ncreated: 2026-12-04\nclosed: 2026-12-04\n---\n**Depends on:** [[2026-12-04-cyc-1]]\n",
        );

        // Check `list --ready --all` emits note, includes `task-on-law` & `prereq-open` (`unblocks == 1`),
        // and excludes `2026-12-03-shared-stem`, `2026-12-04-cyc-1`, and `2026-12-01-law-read-door`!
        let root_ready = call(
            &r,
            Some("list"),
            Some("--ready"),
            &["--all", "--tag", "core"],
            false,
            false,
        );
        assert_eq!(root_ready.code, 0, "{}", root_ready.stdout);
        assert!(
            root_ready
                .stdout
                .contains("note: ignored --all: --ready lists live open unblocked items only"),
            "{}",
            root_ready.stdout
        );
        assert!(
            root_ready.stdout.contains("2026-12-02-task-on-law"),
            "task depending on `new` in-force law must be ready:\n{}",
            root_ready.stdout
        );
        assert!(
            root_ready.stdout.contains("2026-12-03-prereq-open")
                && root_ready.stdout.contains("(unblocks 1)"),
            "prereq unblocking shared-stem task must report `(unblocks 1)`:\n{}",
            root_ready.stdout
        );
        assert!(
            !root_ready.stdout.contains("2026-12-03-shared-stem"),
            "blocked shared-stem task must NOT enter `list --ready`:\n{}",
            root_ready.stdout
        );
        assert!(
            root_ready
                .stdout
                .contains("are ready and have the tag core"),
            "{}",
            root_ready.stdout
        );

        // Contradictory `--ready --status` combinations refuse with exit 2 (`not_done`).
        for bad_args in [
            (
                Some("work/tasks"),
                Some("list"),
                &["--ready", "--status", "taken"][..],
            ),
            (
                Some("work/tasks"),
                Some("list"),
                &["--ready", "--status", "blocked"][..],
            ),
            (
                Some("work/tasks"),
                Some("list"),
                &["--ready", "--status", "done"][..],
            ),
            (
                Some("knowledge/laws"),
                Some("list"),
                &["--ready", "--status", "new"][..],
            ),
            (Some("list"), Some("--ready"), &["--status", "taken"][..]),
        ] {
            let out = call(&r, bad_args.0, bad_args.1, bad_args.2, false, false);
            assert_eq!(out.code, 2, "{bad_args:?}: {}", out.stdout);
            assert!(
                out.stdout.starts_with("NOT DONE — "),
                "{bad_args:?}: {}",
                out.stdout
            );
        }

        // `show 2026-12-03-shared-stem` renders its `Edges:` despite sharing stem with `docs/superpowers/plans/...`!
        let show_shared = call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-03-shared-stem"],
            false,
            false,
        );
        assert_eq!(show_shared.code, 0, "{}", show_shared.stdout);
        assert!(
            show_shared
                .stdout
                .contains("depends_on -> [[2026-12-03-prereq-open]] (open)")
                && show_shared
                    .stdout
                    .contains("dag: waiting_on [[2026-12-03-prereq-open]] (open)"),
            "{}",
            show_shared.stdout
        );

        // `show 2026-12-03-prereq-open`: `**Blocks:** [[missing-downstream-task]]` is inverse `depends_on`,
        // so it routes to `incoming` (`<- depends_on [[missing-downstream-task]] (missing)`), NOT `outgoing`!
        let show_prereq_txt = call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-03-prereq-open"],
            false,
            false,
        );
        assert_eq!(show_prereq_txt.code, 0);
        assert!(
            show_prereq_txt
                .stdout
                .contains("<- depends_on [[missing-downstream-task]] (missing)"),
            "{}",
            show_prereq_txt.stdout
        );
        assert!(
            !show_prereq_txt
                .stdout
                .contains("depends_on -> [[missing-downstream-task]]"),
            "{}",
            show_prereq_txt.stdout
        );

        // `show 2026-12-04-cyc-1`: even though `cyc-2` is `done` (`waiting_on` is empty),
        // `in_cycle` is `true`, `"ready"` is `false`, and `Edges:` renders `dag: cycle`!
        let cyc_txt = call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-04-cyc-1"],
            false,
            false,
        );
        assert_eq!(cyc_txt.code, 0);
        assert!(
            cyc_txt.stdout.contains("  dag: cycle\n"),
            "{}",
            cyc_txt.stdout
        );
        let cyc_json = parse(&call(
            &r,
            Some("work/tasks"),
            Some("show"),
            &["2026-12-04-cyc-1"],
            false,
            true,
        ));
        assert_eq!(cyc_json["edges"]["ready"], false, "{cyc_json}");
        assert_eq!(cyc_json["edges"]["in_cycle"], true, "{cyc_json}");
    }

    #[tokio::test]
    async fn find_meaning_expands_candidate_pool_so_in_force_adr_beyond_limit_promotes_into_top_results(
    ) {
        let r = Repo::new();
        r.write(
            "docs/boxes/codescout/recon/readme.md",
            "---\ntitle: Recon\nlifetime: ledger\nentry_kinds: [recon]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nRecon.\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        for (i, stem) in ["2026-12-05-log-1", "2026-12-05-log-2", "2026-12-05-log-3"]
            .into_iter()
            .enumerate()
        {
            r.write(
                &format!("docs/boxes/codescout/recon/{stem}.md"),
                &format!(
                    "---\nentry_kind: recon\ntitle: Recon note {i}\nstatus: open\nstatus_since: 2026-12-05\ncreated: 2026-12-05\n---\nCites [[2026-12-01-adr-core]].\n"
                ),
            );
        }
        r.write(
            "docs/boxes/knowledge/adr/2026-12-01-adr-core.md",
            "---\nentry_kind: decision\ntitle: Core decision\nstatus: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nAuthoritative decision.\n",
        );

        // The semantic index returns 3 derivative recon logs at ranks 0..2 and the authoritative
        // cited ADR at rank 3 (outside `--limit 2`, inside `pool_limit = 15`).
        let ranked = [
            (
                "codescout/recon",
                "2026-12-05-log-1",
                "open",
                "Recon note 0",
            ),
            (
                "codescout/recon",
                "2026-12-05-log-2",
                "open",
                "Recon note 1",
            ),
            (
                "codescout/recon",
                "2026-12-05-log-3",
                "open",
                "Recon note 2",
            ),
            (
                "knowledge/adr",
                "2026-12-01-adr-core",
                "accepted",
                "Core decision",
            ),
        ];
        // Build `ManyDoor` rows matching `docs/boxes/<box>/<coll>/<stem>.md`.
        struct MultiCollDoor {
            root: PathBuf,
            items: Vec<Value>,
            calls: Mutex<Vec<Value>>,
        }
        #[async_trait::async_trait]
        impl DocDoor for MultiCollDoor {
            async fn call(&self, input: Value) -> Result<Value> {
                self.calls.lock().unwrap().push(input);
                Ok(json!({ "items": self.items }))
            }
            fn root(&self) -> &Path {
                &self.root
            }
        }
        let root_canon = std::fs::canonicalize(r.path()).unwrap();
        let items: Vec<Value> = ranked
            .iter()
            .map(|(coll, stem, status, title)| {
                let abs = root_canon.join(format!("docs/boxes/{coll}/{stem}.md"));
                json!({
                    "key": stem,
                    "abs_path": crate::util::fs::to_forward_slash(&abs),
                    "title": title,
                    "status": status,
                })
            })
            .collect();
        let door = MultiCollDoor {
            root: root_canon,
            items,
            calls: Mutex::new(Vec::new()),
        };
        let targets = collection_targets(r.path());
        let out = find_many_through(
            &door,
            door.root(),
            targets,
            None,
            &strings(&["--meaning", "core decision", "--limit", "2"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        let hits = v["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 2, "{v}");
        assert_eq!(
            hits[0]["key"], "2026-12-01-adr-core",
            "ADR from semantic rank 3 must promote to #1 inside `--limit 2`: {v}"
        );
        assert_eq!(v["has_more"], true, "{v}");
    }

    #[tokio::test]
    async fn single_box_find_meaning_at_zero_vectors_falls_back_to_bm25_kg_over_body_and_closed_entries(
    ) {
        let r = Repo::new();
        r.ledger("k");
        // Title shares zero words with the paraphrased query so `fuse_title_rank` returns empty,
        // while the body holds the matching tokens (`retry`, `budget`, `exhausted`).
        r.write(
            "docs/boxes/k/k/2026-12-01-body-match.md",
            "---\nentry_kind: finding\ntitle: Transient failure handling\nstatus: open\n\
             status_since: 2026-12-01\ncreated: 2026-12-01\n---\n\
             ## Retry budget\n\nWhen the retry budget is exhausted, callers back off.\n",
        );
        // Closed entry matching the same query tokens in body — must remain searchable under
        // `--meaning` semantics.
        r.write(
            "docs/boxes/k/k/2026-12-02-closed-match.md",
            "---\nentry_kind: finding\ntitle: Old queue policy\nstatus: fixed\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             The retry budget was capped at three attempts before backoff.\n",
        );
        // Archived entry matching every query token — must never be searched.
        r.write(
            "docs/boxes/k/k/2026-11-01-archived-match.md",
            "---\nentry_kind: finding\ntitle: How retries end when budget exhausted\n\
             status: fixed\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n\
             archived: 2026-11-02\n---\n\
             Retry budget exhausted.\n",
        );
        // Unrelated entry with zero query tokens.
        r.write(
            "docs/boxes/k/k/2026-12-03-unrelated.md",
            "---\nentry_kind: finding\ntitle: Color palette choices\nstatus: open\n\
             status_since: 2026-12-03\ncreated: 2026-12-03\n---\n\
             Blue and green accents.\n",
        );

        let hint = "0 of the 7 chunks of this checkout's derived index have a vector.";
        let mut door = RankedDoor::new(&r, &[]);
        door.page_metadata["semantic_coverage"] = json!({ "embedded": 0, "chunks": 7 });
        door.page_metadata["hints"]["semantic_coverage_hint"] = json!(hint);

        // Precondition: `box_query` itself returns 0 entries because `fuse_title_rank` checks titles
        // only (>= 60% overlap) and none of the non-archived titles overlap the query.
        let raw_mcp = box_query(&door, "k", "how do retries end when budget is exhausted", 5)
            .await
            .unwrap();
        assert_eq!(raw_mcp["count"], 0, "precondition: {raw_mcp}");

        // Text output with `--limit 1`: surfaces the live body/heading match first, reports
        // `has_more`, prints `semantic_coverage_hint` and the explicit fallback note naming
        // `0 of 7` and `codescout call librarian '{"action":"reindex","scope":"project"}'`.
        let text = find_through(
            &door,
            door.root(),
            "k",
            &strings(&[
                "--meaning",
                "how do retries end when budget is exhausted",
                "--limit",
                "1",
            ]),
            false,
        )
        .await
        .unwrap();
        assert_eq!(text.code, 0, "{text:?}");
        assert!(
            text.stdout
                .starts_with("2026-12-01-body-match  open  Transient failure handling\n"),
            "{text:?}"
        );
        assert!(text.stdout.contains(hint), "{text:?}");
        assert!(
            text.stdout.contains("0 of 7 derived chunks have vectors"),
            "{text:?}"
        );
        assert!(
            text.stdout.contains(
                "codescout call librarian '{\"action\":\"reindex\",\"scope\":\"project\"}'"
            ),
            "{text:?}"
        );

        // JSON output with default limit: includes both live and closed matches, excludes archived
        // and unrelated entries, preserves `semantic_coverage` and `hints`, and records `notes`.
        let json_out = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "how do retries end when budget is exhausted"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(json_out.code, 0, "{json_out:?}");
        let v = parse(&json_out);
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(v["has_more"], false, "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({ "embedded": 0, "chunks": 7 }),
            "{v}"
        );
        assert_eq!(v["hints"]["semantic_coverage_hint"], json!(hint), "{v}");
        let keys: Vec<&str> = v["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            keys,
            vec!["2026-12-01-body-match", "2026-12-02-closed-match"],
            "{v}"
        );
        assert!(
            v["notes"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .any(|n| n.contains("0 of 7 derived chunks have vectors")
                    && n.contains(
                        "codescout call librarian '{\"action\":\"reindex\",\"scope\":\"project\"}'"
                    )),
            "{v}"
        );

        // Verify `--limit 1` sets `has_more: true` in JSON too.
        let capped = find_through(
            &door,
            door.root(),
            "k",
            &strings(&[
                "--meaning",
                "how do retries end when budget is exhausted",
                "--limit",
                "1",
            ]),
            true,
        )
        .await
        .unwrap();
        let vc = parse(&capped);
        assert_eq!(vc["hits"].as_array().unwrap().len(), 1, "{vc}");
        assert_eq!(vc["has_more"], true, "{vc}");

        // Zero-match query at `0 of 7`: still exit 0, `shown: true`, empty hits, preserves
        // `semantic_coverage` and `hints`, and does not claim unembedded entries were not searched.
        let empty = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "quantum xylophone"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(empty.code, 0, "{empty:?}");
        let ve = parse(&empty);
        assert_eq!(ve["shown"], true, "{ve}");
        assert!(ve["hits"].as_array().unwrap().is_empty(), "{ve}");
        assert_eq!(ve["semantic_coverage"]["chunks"], 7, "{ve}");
        assert!(
            !ve["scope"].as_str().unwrap().contains("is never ranked"),
            "{ve}"
        );
    }

    #[tokio::test]
    async fn multi_box_find_meaning_at_zero_vectors_ranks_normative_body_matches_with_bm25_kg() {
        let r = Repo::new();
        r.write(
            "docs/boxes/codescout/recon/readme.md",
            "---\ntitle: Recon\nlifetime: ledger\nentry_kinds: [recon]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRecon.\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r.write(
            "docs/boxes/quality/bugs/readme.md",
            "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\n---\nBugs.\n",
        );
        // Alphabetically first noisy telemetry log mentioning the same body terms.
        r.write(
            "docs/boxes/codescout/recon/2026-12-20-recon-vectors.md",
            "---\nentry_kind: recon\ntitle: Session scratchpad\nstatus: open\n\
             status_since: 2026-12-20\ncreated: 2026-12-20\n---\n\
             Noticed sqlite-vec sidecar locking while reading derived vectors. \
             Cites [[2026-11-18-sqlite-vec-sidecar]].\n",
        );
        // Authoritative ADR whose body holds the key terms (title does NOT share >= 60% of the
        // paraphrased query words) and receives a live incoming KG citation from the recon entry.
        r.write(
            "docs/boxes/knowledge/adr/2026-11-18-sqlite-vec-sidecar.md",
            "---\nentry_kind: decision\ntitle: Local derived vector storage\nstatus: accepted\n\
             status_since: 2026-11-18\ncreated: 2026-11-18\n---\n\
             ## Sidecar locking\n\n\
             The sqlite-vec sidecar holds derived vectors locally without server locks.\n",
        );
        // An unrelated ADR matching only 1 incidental token (`locks`) — must NOT outrank the
        // multi-token topical hits.
        r.write(
            "docs/boxes/knowledge/adr/2026-11-10-unrelated-lock.md",
            "---\nentry_kind: decision\ntitle: Unrelated policy\nstatus: accepted\n\
             status_since: 2026-11-10\ncreated: 2026-11-10\n---\n\
             Avoids global locks during startup.\n",
        );
        // Closed bug also matching via body.
        r.write(
            "docs/boxes/quality/bugs/2026-12-15-sidecar-lock-bug.md",
            "---\nentry_kind: bug\ntitle: Transient failure\nstatus: fixed\n\
             status_since: 2026-12-15\ncreated: 2026-12-15\n---\n\
             Fixed sqlite-vec sidecar locking during derived vector reads.\n",
        );

        struct ZeroCoverageDoor {
            root: PathBuf,
            page: Value,
        }
        #[async_trait::async_trait]
        impl DocDoor for ZeroCoverageDoor {
            async fn call(&self, _input: Value) -> Result<Value> {
                Ok(self.page.clone())
            }
            fn root(&self) -> &Path {
                &self.root
            }
        }

        let hint = "0 of the 15 chunks of this checkout's derived index have a vector.";
        let root_canon = std::fs::canonicalize(r.path()).unwrap();
        let door = ZeroCoverageDoor {
            root: root_canon,
            page: json!({
                "items": [],
                "semantic_coverage": { "embedded": 0, "chunks": 15 },
                "hints": { "semantic_coverage_hint": hint },
            }),
        };
        let query = "why does sqlite vec sidecar locking happen on derived vectors";

        // JSON mode: authoritative ADR ranks #1 above the alphabetically earlier recon log,
        // single-token unrelated ADR is filtered out, `semantic_coverage` + `hints` + `notes`
        // survive, exit 0.
        let targets = collection_targets(r.path());
        let json_out = find_many_through(
            &door,
            door.root(),
            targets.clone(),
            None,
            &strings(&["--meaning", query, "--limit", "2"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(json_out.code, 0, "{json_out:?}");
        let v = parse(&json_out);
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(v["has_more"], true, "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({ "embedded": 0, "chunks": 15 }),
            "{v}"
        );
        assert_eq!(v["hints"]["semantic_coverage_hint"], json!(hint), "{v}");
        let hits = v["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 2, "{v}");
        assert_eq!(
            hits[0]["box"], "adr",
            "normative cited ADR must rank #1 over alphabetical recon log: {v}"
        );
        assert_eq!(hits[0]["key"], "2026-11-18-sqlite-vec-sidecar", "{v}");
        assert!(
            hits.iter().all(|h| h["key"] != "2026-11-10-unrelated-lock"),
            "1-token incidental ADR must not hijack multi-token results: {v}"
        );
        assert!(
            v["notes"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .any(|n| n.contains("0 of 15 derived chunks have vectors")
                    && n.contains(
                        "codescout call librarian '{\"action\":\"reindex\",\"scope\":\"project\"}'"
                    )),
            "{v}"
        );

        // Text mode prints the ranked hits, `semantic_coverage_hint`, and explicit fallback note.
        let text = find_many_through(
            &door,
            door.root(),
            targets.clone(),
            None,
            &strings(&["--meaning", query, "--limit", "2"]),
            false,
        )
        .await
        .unwrap();
        assert_eq!(text.code, 0, "{text:?}");
        assert!(
            text.stdout.starts_with(
                "adr  2026-11-18-sqlite-vec-sidecar  accepted  Local derived vector storage\n"
            ),
            "{text:?}"
        );
        assert!(text.stdout.contains(hint), "{text:?}");
        assert!(
            text.stdout.contains("0 of 15 derived chunks have vectors"),
            "{text:?}"
        );
        assert!(
            text.stdout.contains(
                "codescout call librarian '{\"action\":\"reindex\",\"scope\":\"project\"}'"
            ),
            "{text:?}"
        );

        // With higher `--limit`, the closed bug also surfaces while the 1-token unrelated ADR stays out.
        let all_out = find_many_through(
            &door,
            door.root(),
            targets,
            None,
            &strings(&["--meaning", query, "--limit", "5"]),
            true,
        )
        .await
        .unwrap();
        let va = parse(&all_out);
        let all_keys: Vec<&str> = va["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["key"].as_str().unwrap())
            .collect();
        assert!(
            all_keys.contains(&"2026-12-15-sidecar-lock-bug"),
            "closed bug must remain searchable under --meaning fallback: {va}"
        );
        assert!(
            !all_keys.contains(&"2026-11-10-unrelated-lock"),
            "1-token unrelated ADR must remain filtered out: {va}"
        );
        assert_eq!(va["has_more"], false, "{va}");
    }

    #[tokio::test]
    async fn find_meaning_control_with_embedded_nonzero_keeps_semantic_ranking_without_body_override(
    ) {
        let r = Repo::new();
        r.ledger("k");
        // Semantic hit returned by the vector store (does NOT contain the literal query words).
        r.write(
            "docs/boxes/k/k/2026-12-01-semantic-hit.md",
            "---\nentry_kind: finding\ntitle: Exponential backoff curve\nstatus: open\n\
             status_since: 2026-12-01\ncreated: 2026-12-01\n---\n\
             Delays double between consecutive attempts.\n",
        );
        // Body-matching entry that the semantic store did NOT return.
        r.write(
            "docs/boxes/k/k/2026-12-02-lexical-only.md",
            "---\nentry_kind: finding\ntitle: Unrelated heading\nstatus: open\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             Retry budget exhausted immediately on timeout.\n",
        );

        // Single-box control: `embedded == 2 > 0` (partial or full coverage) keeps semantic
        // ranking and must NOT trigger the full-body zero-vector fallback.
        let mut door = RankedDoor::new(
            &r,
            &[(
                "2026-12-01-semantic-hit",
                "open",
                "Exponential backoff curve",
            )],
        );
        door.page_metadata["semantic_coverage"] = json!({ "embedded": 2, "chunks": 4 });
        let out = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "retry budget exhausted timeout"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        let keys: Vec<&str> = v["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            keys,
            vec!["2026-12-01-semantic-hit"],
            "embedded > 0 must keep semantic ranking without full-body override: {v}"
        );
        assert!(
            v.get("notes").is_none(),
            "embedded > 0 must not emit zero-vector fallback note: {v}"
        );

        // Multi-box control: `embedded == 1 > 0` with empty semantic hits also does NOT trigger
        // the zero-vector full-body fallback.
        let mut many_door = ManyDoor::new(&r, &[]);
        many_door.page_metadata["semantic_coverage"] = json!({ "embedded": 1, "chunks": 4 });
        let targets = collection_targets(r.path());
        let mout = find_many_through(
            &many_door,
            many_door.root(),
            targets,
            None,
            &strings(&["--meaning", "retry budget exhausted timeout"]),
            true,
        )
        .await
        .unwrap();
        let mv = parse(&mout);
        assert!(
            mv["hits"].as_array().unwrap().is_empty(),
            "multi-box embedded > 0 with 0 semantic hits must not trigger full-body override: {mv}"
        );
        assert!(mv.get("notes").is_none(), "{mv}");
    }

    #[tokio::test]
    async fn zero_vector_fallback_resolves_stemmed_and_unmatched_tokens_for_bm25_and_structural_tiers(
    ) {
        // Subcase A & B & D: single-box stemmed title ranking, silent-`e` stemming, punctuation,
        // and non-ASCII queries.
        let r = Repo::new();
        r.ledger("k");
        // Older entry with stem-matching title (`Retry policy`).
        r.write(
            "docs/boxes/k/k/2026-12-01-retry-policy.md",
            "---\nentry_kind: finding\ntitle: Retry policy\nstatus: open\n\
             status_since: 2026-12-01\ncreated: 2026-12-01\n---\n\
             When a call fails, retry up to three times.\n",
        );
        // Newer entry (listed first in reverse-chronological `rows`) with body-only stem match.
        r.write(
            "docs/boxes/k/k/2026-12-02-misc-notes.md",
            "---\nentry_kind: finding\ntitle: Misc notes\nstatus: open\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             We should retry later.\n",
        );
        // Entry matching via silent-`e` inflections (`cached` <-> `cache`, `archived` <-> `archive`).
        r.write(
            "docs/boxes/k/k/2026-12-03-cache-archive.md",
            "---\nentry_kind: finding\ntitle: Archive cache policy\nstatus: open\n\
             status_since: 2026-12-03\ncreated: 2026-12-03\n---\n\
             Stale cache entries move to archive with marker ??? and über.\n",
        );

        let mut door = RankedDoor::new(&r, &[]);
        door.page_metadata["semantic_coverage"] = json!({ "embedded": 0, "chunks": 5 });

        // `"retries"` resolves to `"retry"` for `rank_lexical_hits`, so the older title match
        // (`Retry policy`) outranks the newer body-only entry (`Misc notes`).
        let stem_out = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "retries"]),
            true,
        )
        .await
        .unwrap();
        let sv = parse(&stem_out);
        let skeys: Vec<&str> = sv["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            skeys,
            vec!["2026-12-01-retry-policy", "2026-12-02-misc-notes"],
            "stemmed query must score title match above newer body mention: {sv}"
        );

        // Silent-`e` inflections (`cached`, `archived`) match `cache` and `archive`.
        let silent_e_out = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "how are cached entries archived"]),
            true,
        )
        .await
        .unwrap();
        let sev = parse(&silent_e_out);
        assert_eq!(
            sev["hits"][0]["key"], "2026-12-03-cache-archive",
            "silent-e inflections must match cache/archive: {sev}"
        );

        // Punctuation-only and non-ASCII queries work cleanly without panicking.
        let punct = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "???"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(punct.code, 0, "{punct:?}");
        assert_eq!(parse(&punct)["hits"][0]["key"], "2026-12-03-cache-archive");

        let unicode = find_through(
            &door,
            door.root(),
            "k",
            &strings(&["--meaning", "über"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(unicode.code, 0, "{unicode:?}");
        assert_eq!(
            parse(&unicode)["hits"][0]["key"],
            "2026-12-03-cache-archive"
        );

        // Subcase C: a zero-DF natural-language filler word (`happen`) must be dropped before
        // `rank_lexical_hits` so the 4-token open bug keeps its `all_on_line` structural tier
        // (+1.40) and beats a 2-token ADR (+1.45 standing).
        let r2 = Repo::new();
        r2.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r2.write(
            "docs/boxes/quality/bugs/readme.md",
            "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\n---\nBugs.\n",
        );
        r2.write(
            "docs/boxes/knowledge/adr/2026-11-10-advisory-lock.md",
            "---\nentry_kind: decision\ntitle: Advisory lock\nstatus: accepted\n\
             status_since: 2026-11-10\ncreated: 2026-11-10\n---\n\
             We use sqlite advisory locking for writes.\n",
        );
        r2.write(
            "docs/boxes/quality/bugs/2026-12-15-sidecar-hang.md",
            "---\nentry_kind: bug\ntitle: Startup hang\nstatus: open\n\
             status_since: 2026-12-15\ncreated: 2026-12-15\n---\n\
             The sqlite-vec sidecar locking hangs on startup.\n",
        );
        let mut many_door = ManyDoor::new(&r2, &[]);
        many_door.page_metadata["semantic_coverage"] = json!({ "embedded": 0, "chunks": 6 });
        let targets = collection_targets(r2.path());
        let out2 = find_many_through(
            &many_door,
            many_door.root(),
            targets,
            None,
            &strings(&["--meaning", "why does sqlite vec sidecar locking happen"]),
            true,
        )
        .await
        .unwrap();
        let v2 = parse(&out2);
        assert_eq!(
            v2["hits"][0]["key"], "2026-12-15-sidecar-hang",
            "zero-DF filler word `happen` must not disable all_on_line for the 4-token bug: {v2}"
        );
    }

    #[tokio::test]
    async fn multi_box_zero_vector_fallback_skips_not_searched_boxes() {
        let r = Repo::new();
        r.write(
            "docs/boxes/good/good/readme.md",
            "---\ntitle: Good\nlifetime: ledger\nentry_kinds: [finding]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nGood.\n",
        );
        r.write(
            "docs/boxes/good/good/2026-12-01-sidecar.md",
            "---\nentry_kind: finding\ntitle: Sidecar note\nstatus: open\n\
             status_since: 2026-12-01\ncreated: 2026-12-01\n---\n\
             Derived vector sidecar details.\n",
        );
        // Unopenable collection (missing required `statuses`/`lifetime` frontmatter) so
        // `boxes_query` records it in `not_searched`.
        r.write("docs/boxes/bad/bad/readme.md", "---\ntitle: Bad\n---\n");

        let mut door = ManyDoor::new(&r, &[]);
        door.page_metadata["semantic_coverage"] = json!({ "embedded": 0, "chunks": 4 });
        let targets = collection_targets(r.path());
        assert_eq!(targets.len(), 2, "{targets:?}");
        let out = find_many_through(
            &door,
            door.root(),
            targets,
            None,
            &strings(&["--meaning", "derived vector sidecar"]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["boxes_searched"], 1, "{v}");
        assert_eq!(v["not_searched_boxes"][0]["key"], "bad", "{v}");
        assert_eq!(v["hits"][0]["box"], "good", "{v}");
        assert_eq!(v["hits"][0]["key"], "2026-12-01-sidecar", "{v}");
    }

    /// End-to-end verification through the real `LibrarianDoor`, real SQLite `.codescout/derived.db`
    /// (`chunks > 0`), and real `SqliteVecDerivedStore` with 0 embedded vectors (`embedded == 0`):
    /// both single-box (`find_through`) and multi-box (`find_many_through`) receive the real
    /// `doc(find)` `semantic_coverage` + `hints.semantic_coverage_hint` and fall back to BM25 + KG
    /// authority ranking.
    #[tokio::test]
    async fn find_meaning_through_real_librarian_door_and_sqlite_vec_at_zero_vectors() {
        use super::super::door::LibrarianDoor;
        use crate::librarian::derived_vectors::test_support::InMemoryDerivedFactory;
        use crate::librarian::derived_vectors::{DerivedVectorStore, SqliteVecDerivedStore};
        use crate::librarian::embedding::EmbeddingService;
        use crate::librarian::tools::TestToolContextBuilder;
        use crate::librarian::workspace::{Root, WorkspaceConfig};
        use std::sync::Arc;

        struct UnitEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for UnitEmbedder {
            fn dimensions(&self) -> usize {
                4
            }
            async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
                Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
            }
        }

        let r = Repo::new();
        let root = std::fs::canonicalize(r.path()).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        r.write(
            "docs/boxes/codescout/recon/readme.md",
            "---\ntitle: Recon\nlifetime: ledger\nentry_kinds: [recon]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRecon.\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/readme.md",
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        );
        r.write(
            "docs/boxes/codescout/recon/2026-12-20-recon-vectors.md",
            "---\nentry_kind: recon\ntitle: Session scratchpad\nstatus: open\n\
             status_since: 2026-12-20\ncreated: 2026-12-20\n---\n\
             Observed sqlite-vec sidecar locking while reading derived vectors. \
             Cites [[2026-11-18-sqlite-vec-sidecar]].\n",
        );
        r.write(
            "docs/boxes/knowledge/adr/2026-11-18-sqlite-vec-sidecar.md",
            "---\nentry_kind: decision\ntitle: Local derived vector storage\nstatus: accepted\n\
             status_since: 2026-11-18\ncreated: 2026-11-18\n---\n\
             ## Sidecar locking\n\n\
             The sqlite-vec sidecar holds derived vectors locally without server locks.\n",
        );
        crate::librarian::derived::testkit::committed_checkout(
            &root,
            &[(
                ".gitignore",
                &format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE),
            )],
        );
        let project =
            crate::librarian::current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        // Real `SqliteVecDerivedStore` with zero upserted vectors (`embedded == 0 && chunks > 0`).
        let store: Arc<dyn DerivedVectorStore> = Arc::new(SqliteVecDerivedStore::new(&root));
        let ctx = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(UnitEmbedder))))
            .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)))
            .build();
        let door = LibrarianDoor::new(&ctx).unwrap();

        // Single-box real E2E: paraphrased body query over `knowledge/adr`.
        let single_json = find_through(
            &door,
            door.root(),
            "knowledge/adr",
            &strings(&[
                "--meaning",
                "why does sqlite vec sidecar locking happen on derived vectors",
            ]),
            true,
        )
        .await
        .unwrap();
        assert_eq!(single_json.code, 0, "{single_json:?}");
        let sv = parse(&single_json);
        let chunks = sv["semantic_coverage"]["chunks"].as_u64().unwrap();
        assert_eq!(sv["semantic_coverage"]["embedded"], 0, "{sv}");
        assert!(chunks > 0, "{sv}");
        assert!(
            sv["hints"]["semantic_coverage_hint"]
                .as_str()
                .is_some_and(|h| h.contains(&format!("0 of the {chunks} chunks"))),
            "{sv}"
        );
        assert_eq!(
            sv["hits"][0]["key"], "2026-11-18-sqlite-vec-sidecar",
            "{sv}"
        );
        assert!(
            sv["notes"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .any(|n| n.contains(&format!("0 of {chunks} derived"))
                    && n.contains(
                        "codescout call librarian '{\"action\":\"reindex\",\"scope\":\"project\"}'"
                    )),
            "{sv}"
        );

        // Multi-box real E2E: authoritative ADR outranks alphabetically earlier recon scratchpad.
        let targets = collection_targets(&root);
        let multi_text = find_many_through(
            &door,
            door.root(),
            targets.clone(),
            None,
            &strings(&[
                "--meaning",
                "why does sqlite vec sidecar locking happen on derived vectors",
            ]),
            false,
        )
        .await
        .unwrap();
        assert_eq!(multi_text.code, 0, "{multi_text:?}");
        assert!(
            multi_text.stdout.starts_with(
                "adr  2026-11-18-sqlite-vec-sidecar  accepted  Local derived vector storage\n"
            ),
            "{multi_text:?}"
        );
        assert!(
            multi_text
                .stdout
                .contains(&format!("0 of the {chunks} chunks")),
            "{multi_text:?}"
        );
        assert!(
            multi_text.stdout.contains(
                "codescout call librarian '{\"action\":\"reindex\",\"scope\":\"project\"}'"
            ),
            "{multi_text:?}"
        );
    }

    #[test]
    fn show_fast_index_path_matches_full_graph_fallback_across_all_edge_cases() {
        use crate::librarian::derived::reader::open_fresh;
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::lifecycle::anchor::{hash_text, parse_target, Source};

        let engine_v1 = "pub fn run() -> u32 {\n    1\n}\n";
        let target = parse_target("src/engine.rs#run").unwrap();
        let src_v1 = Source::new(engine_v1);
        let h_v1 = hash_text(&src_v1.cut(&target).unwrap());

        let adr_root = format!(
            "---\nentry_kind: decision\ntitle: Root ADR\nstatus: accepted\n\
             status_since: 2026-12-01\ncreated: 2026-12-01\n\
             anchors:\n- src/engine.rs#run sha256:{h_v1}\n---\nRoot decision.\n"
        );
        let adr_mid = "---\nentry_kind: decision\ntitle: Mid ADR\nstatus: accepted\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             **Rests on:** [[2026-12-01-adr-root]]\n";
        let adr_rival = "---\nentry_kind: decision\ntitle: Rival ADR\nstatus: accepted\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             **Conflicts with:** [[2026-12-01-adr-root]]\n";
        let adr_draft_rival = "---\nentry_kind: decision\ntitle: Draft Rival\nstatus: proposed\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             **Conflicts with:** [[2026-12-01-adr-root]]\n";
        let task_prereq = "---\nentry_kind: task\ntitle: Prereq\nstatus: open\n\
             status_since: 2026-12-03\ncreated: 2026-12-03\n---\n\
             **Blocks:** [[missing-downstream]]\n";
        let task_mid = "---\nentry_kind: task\ntitle: Mid Task\nstatus: open\n\
             status_since: 2026-12-04\ncreated: 2026-12-04\n---\n\
             **Depends on:** [[2026-12-03-task-prereq]]\n\
             **Implements:** [[2026-12-02-adr-mid]]\n";
        let task_leaf = "---\nentry_kind: task\ntitle: Leaf Task\nstatus: open\n\
             status_since: 2026-12-05\ncreated: 2026-12-05\n---\n\
             **Depends on:** [[2026-12-04-task-mid]]\n\
             **Depends on:** [[2026-12-06-dropped-dep]]\n\
             **Relates to:** [[other-repo/external-doc]]\n";
        let task_dropped = "---\nentry_kind: task\ntitle: Dropped Dep\nstatus: dropped\n\
             status_since: 2026-12-06\ncreated: 2026-12-06\nclosed: 2026-12-06\n---\nDropped.\n";
        let task_cyc1 = "---\nentry_kind: task\ntitle: Cycle 1\nstatus: open\n\
             status_since: 2026-12-07\ncreated: 2026-12-07\n---\n\
             **Depends on:** [[2026-12-08-cyc-2]]\n";
        let task_cyc2 = "---\nentry_kind: task\ntitle: Cycle 2\nstatus: done\n\
             status_since: 2026-12-08\ncreated: 2026-12-08\nclosed: 2026-12-08\n---\n\
             **Depends on:** [[2026-12-07-cyc-1]]\n";
        let task_shared = "---\nentry_kind: task\ntitle: Shared Stem\nstatus: open\n\
             status_since: 2026-12-09\ncreated: 2026-12-09\n---\n\
             **Depends on:** [[2026-12-03-task-prereq]]\n";
        let task_isolated = format!(
            "---\nentry_kind: task\ntitle: Anchored Isolated\nstatus: open\n\
             status_since: 2026-12-10\ncreated: 2026-12-10\n\
             anchors:\n- src/engine.rs#run sha256:{h_v1}\n---\nNo edges, anchored.\n"
        );
        let support_doc = format!(
            "---\nentry_kind: task\ntitle: Inverse Support\nstatus: open\n\
             status_since: 2026-12-11\ncreated: 2026-12-11\n\
             anchors:\n- src/engine.rs#run sha256:{h_v1}\n---\n\
             **Supports:** [[2026-12-12-supported-adr:Z-9]]\n"
        );
        let supported_adr = "---\nentry_kind: decision\ntitle: Supported ADR\nstatus: accepted\n\
             status_since: 2026-12-12\ncreated: 2026-12-12\n---\nSupported via inverse.\n";
        let self_repo_qualified =
            "---\nentry_kind: decision\ntitle: Self Repo Cite\nstatus: accepted\n\
             status_since: 2026-12-13\ncreated: 2026-12-13\n---\n\
             **Rests on:** [[codescout/2026-12-01-adr-root]]\n";

        let files: Vec<(&str, &str)> = vec![
            (".codescout/repo.toml", "name = \"codescout\"\n"),
            ("src/engine.rs", engine_v1),
            (
                "docs/boxes/knowledge/adr/readme.md",
                "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
            ),
            (
                "docs/boxes/work/tasks/readme.md",
                "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n",
            ),
            ("docs/boxes/knowledge/adr/2026-12-01-adr-root.md", &adr_root),
            ("docs/boxes/knowledge/adr/2026-12-02-adr-mid.md", adr_mid),
            (
                "docs/boxes/knowledge/adr/2026-12-02-adr-rival.md",
                adr_rival,
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-02-adr-draft-rival.md",
                adr_draft_rival,
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-12-supported-adr.md",
                supported_adr,
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-13-self-repo-cite.md",
                self_repo_qualified,
            ),
            (
                "docs/boxes/work/tasks/2026-12-03-task-prereq.md",
                task_prereq,
            ),
            ("docs/boxes/work/tasks/2026-12-04-task-mid.md", task_mid),
            ("docs/boxes/work/tasks/2026-12-05-task-leaf.md", task_leaf),
            (
                "docs/boxes/work/tasks/2026-12-06-dropped-dep.md",
                task_dropped,
            ),
            ("docs/boxes/work/tasks/2026-12-07-cyc-1.md", task_cyc1),
            ("docs/boxes/work/tasks/2026-12-08-cyc-2.md", task_cyc2),
            (
                "docs/boxes/work/tasks/2026-12-09-shared-stem.md",
                task_shared,
            ),
            (
                "docs/superpowers/plans/2026-12-09-shared-stem.md",
                "# Shared plan\n\nPlan text.\n",
            ),
            (
                "docs/boxes/work/tasks/2026-12-10-task-isolated.md",
                &task_isolated,
            ),
            (
                "docs/boxes/work/tasks/2026-12-11-support-doc.md",
                &support_doc,
            ),
        ];

        let (_tmp, root) = opted_in(&files);
        // Mutate `src/engine.rs` so `adr-root`, `task-isolated`, and `support-doc` are directly
        // SUSPECT and `adr-mid`, `task-mid`, and `supported-adr` (via unresolved inverse token
        // `[[2026-12-12-supported-adr:Z-9]]`) become transitively SUSPECT.
        std::fs::write(
            root.join("src/engine.rs"),
            "pub fn run() -> u32 {\n    99\n}\n",
        )
        .unwrap();

        let cases = [
            ("knowledge/adr", "2026-12-01-adr-root"),
            ("knowledge/adr", "2026-12-02-adr-mid"),
            ("knowledge/adr", "2026-12-02-adr-rival"),
            ("knowledge/adr", "2026-12-02-adr-draft-rival"),
            ("knowledge/adr", "2026-12-12-supported-adr"),
            ("knowledge/adr", "2026-12-13-self-repo-cite"),
            ("work/tasks", "2026-12-03-task-prereq"),
            ("work/tasks", "2026-12-04-task-mid"),
            ("work/tasks", "2026-12-05-task-leaf"),
            ("work/tasks", "2026-12-07-cyc-1"),
            ("work/tasks", "2026-12-08-cyc-2"),
            ("work/tasks", "2026-12-09-shared-stem"),
            ("work/tasks", "2026-12-10-task-isolated"),
            ("work/tasks", "2026-12-11-support-doc"),
        ];

        // Capture full-graph fallback outputs BEFORE building `derived.db`.
        let mut fallback_outputs = Vec::new();
        for &(coll, entry) in &cases {
            let txt = show(&root, coll, &[entry.to_string()], false).unwrap();
            let js = show(&root, coll, &[entry.to_string()], true).unwrap();
            assert_eq!(txt.code, 0, "{coll}/{entry}: {txt:?}");
            assert_eq!(js.code, 0, "{coll}/{entry}: {js:?}");
            fallback_outputs.push((txt.stdout, js.stdout));
        }

        // Build fresh `derived.db` so `inspect_show_edges` takes the fast single-entry index path.
        drop(open_fresh(&root).unwrap());

        let overlay_ctx = crate::librarian::kg::overlay::OverlayContext::from_env();
        let overlay_claimed =
            crate::librarian::kg::overlay::active_claimed_keys_readonly(&root, &overlay_ctx);

        for (idx, &(coll, entry)) in cases.iter().enumerate() {
            // 1. Direct struct-level parity between fast path (must hit index!) and full path.
            let loaded = load_collection_lenient(&root, coll).unwrap();
            let all = rows(&loaded);
            let row = resolve(&all, entry, coll).unwrap();
            let file_text = std::fs::read_to_string(root.join(&row.node.rel_path)).unwrap();
            let hasher_cell: OnceCell<timeline::load::WorktreeHasher<'_>> = OnceCell::new();
            let get_hasher =
                || hasher_cell.get_or_init(|| timeline::load::WorktreeHasher::new(&root));
            let direct_reasons = if row.node.meta.anchors.is_empty() {
                Vec::new()
            } else {
                let h = get_hasher();
                anchor_reasons(&row.node.meta, &|t| h.hash(t))
            };
            let graph = RepoGraph::new(&root);
            let fast = inspect_show_edges_from_index(
                &graph,
                &loaded,
                row,
                &file_text,
                &direct_reasons,
                &get_hasher,
                &overlay_ctx,
                &overlay_claimed,
            )
            .unwrap_or_else(|| panic!("{coll}/{entry}: expected fast index hit"));
            let full = inspect_show_edges_full(
                &graph,
                &loaded,
                row,
                &get_hasher,
                &overlay_ctx,
                &overlay_claimed,
            );
            assert_eq!(
                fast, full,
                "{coll}/{entry}: ShowEdges mismatch between fast index path and full graph path"
            );

            // 2. End-to-end text & JSON output parity against pre-index fallback outputs.
            let txt = show(&root, coll, &[entry.to_string()], false).unwrap();
            let js = show(&root, coll, &[entry.to_string()], true).unwrap();
            assert_eq!(
                txt.stdout, fallback_outputs[idx].0,
                "{coll}/{entry}: text output diverged with derived.db"
            );
            assert_eq!(
                js.stdout, fallback_outputs[idx].1,
                "{coll}/{entry}: JSON output diverged with derived.db"
            );
        }

        // Spot-check key multi-hop, B1, and B2 invariants on the fast path.
        let supported_txt = show(
            &root,
            "knowledge/adr",
            &["2026-12-12-supported-adr".into()],
            false,
        )
        .unwrap()
        .stdout;
        assert!(
            supported_txt.contains("SUSPECT: rests on [[2026-12-11-support-doc]], which is suspect"),
            "unresolved inverse token [[self:Z-9]] must still propagate SUSPECT on fast path: {supported_txt}"
        );
        let self_repo_txt = show(
            &root,
            "knowledge/adr",
            &["2026-12-13-self-repo-cite".into()],
            false,
        )
        .unwrap()
        .stdout;
        assert!(
            !self_repo_txt.contains("(cross-repo)"),
            "own-repo qualified citation must not be reported as cross-repo: {self_repo_txt}"
        );
        let prereq_txt = show(
            &root,
            "work/tasks",
            &["2026-12-03-task-prereq".into()],
            false,
        )
        .unwrap()
        .stdout;
        assert!(
            prereq_txt.contains("dag: ready (unblocks 3)"),
            "prereq unblocks task-mid, task-leaf (2-hop), and shared-stem: {prereq_txt}"
        );
        let mid_txt = show(&root, "work/tasks", &["2026-12-04-task-mid".into()], false)
            .unwrap()
            .stdout;
        assert!(
            mid_txt
                .contains("SUSPECT: implements [[2026-12-02-adr-mid]] -> [[2026-12-01-adr-root]]"),
            "2-hop transitive suspect must work on fast path: {mid_txt}"
        );
    }

    #[test]
    fn show_fast_index_path_handles_missing_ambiguous_superseded_foundations_and_uncommitted_edits_readonly(
    ) {
        use crate::librarian::derived::reader::open_fresh;
        use crate::librarian::derived::testkit::opted_in;

        let files: Vec<(&str, &str)> = vec![
            (
                "docs/boxes/knowledge/adr/readme.md",
                "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-01-old-adr.md",
                "---\nentry_kind: decision\ntitle: Old ADR\nstatus: superseded\n\
                 status_since: 2026-12-10\ncreated: 2026-12-01\n---\n\
                 **Superseded by:** [[2026-12-10-new-adr]]\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-10-new-adr.md",
                "---\nentry_kind: decision\ntitle: New ADR\nstatus: accepted\n\
                 status_since: 2026-12-10\ncreated: 2026-12-10\n---\nReplacement.\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-02-dup-key.md",
                "---\nentry_kind: decision\ntitle: Dup ADR\nstatus: accepted\n\
                 status_since: 2026-12-02\ncreated: 2026-12-02\n---\nDup.\n",
            ),
            (
                "docs/superpowers/plans/2026-12-02-dup-key.md",
                "# Dup Plan\n\nShares key.\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-05-consumer-adr.md",
                "---\nentry_kind: decision\ntitle: Consumer ADR\nstatus: accepted\n\
                 status_since: 2026-12-05\ncreated: 2026-12-05\n---\n\
                 **Rests on:** [[2026-12-01-old-adr]]\n\
                 **Rests on:** [[2026-12-02-dup-key]]\n\
                 **Rests on:** [[missing-foundation]]\n",
            ),
        ];

        let (_tmp, root) = opted_in(&files);
        drop(open_fresh(&root).unwrap());

        // Make an uncommitted working-tree edit to `consumer-adr` after `open_fresh`: the fast
        // path must refresh in memory without mutating any file under `.codescout/`.
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-05-consumer-adr.md"),
            "---\nentry_kind: decision\ntitle: Consumer ADR\nstatus: accepted\n\
             status_since: 2026-12-05\ncreated: 2026-12-05\n---\n\
             **Rests on:** [[2026-12-01-old-adr]]\n\
             **Rests on:** [[2026-12-02-dup-key]]\n\
             **Rests on:** [[missing-foundation]]\n\
             **Depends on:** [[2026-12-10-new-adr]]\n",
        )
        .unwrap();

        let snap_codescout = || -> BTreeMap<String, Vec<u8>> {
            std::fs::read_dir(root.join(".codescout"))
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter(|e| e.path().is_file())
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        std::fs::read(e.path()).unwrap(),
                    )
                })
                .collect()
        };
        let before_db = snap_codescout();

        let loaded = load_collection_lenient(&root, "knowledge/adr").unwrap();
        let all = rows(&loaded);
        let row = resolve(&all, "2026-12-05-consumer-adr", "knowledge/adr").unwrap();
        let file_text = std::fs::read_to_string(root.join(&row.node.rel_path)).unwrap();
        let hasher_cell: OnceCell<timeline::load::WorktreeHasher<'_>> = OnceCell::new();
        let get_hasher = || hasher_cell.get_or_init(|| timeline::load::WorktreeHasher::new(&root));
        let overlay_ctx = crate::librarian::kg::overlay::OverlayContext::from_env();
        let overlay_claimed =
            crate::librarian::kg::overlay::active_claimed_keys_readonly(&root, &overlay_ctx);

        let graph = RepoGraph::new(&root);
        let fast = inspect_show_edges_from_index(
            &graph,
            &loaded,
            row,
            &file_text,
            &[],
            &get_hasher,
            &overlay_ctx,
            &overlay_claimed,
        )
        .expect("fast path must hit refreshed in-memory index");
        let full = inspect_show_edges_full(
            &graph,
            &loaded,
            row,
            &get_hasher,
            &overlay_ctx,
            &overlay_claimed,
        );
        assert_eq!(fast, full);
        assert_eq!(fast.suspect.len(), 3, "{:?}", fast.suspect);
        assert!(
            fast.suspect
                .iter()
                .any(|s| s.contains("superseded by [[2026-12-10-new-adr]]")),
            "{:?}",
            fast.suspect
        );
        assert!(
            fast.suspect.iter().any(|s| s.contains("names 2 documents")),
            "{:?}",
            fast.suspect
        );
        assert!(
            fast.suspect.iter().any(|s| s.contains("names no document")),
            "{:?}",
            fast.suspect
        );
        assert_eq!(
            snap_codescout(),
            before_db,
            "fast show read must not modify .codescout/ on disk"
        );
    }

    #[test]
    fn show_opens_derived_index_at_most_once_on_fast_path_and_on_fallback() {
        use crate::librarian::derived::reader::{open_fresh, READONLY_OPENS};
        use crate::librarian::derived::testkit::opted_in;

        const README: &str = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        const ENTRY: &str = "---\nentry_kind: decision\ntitle: First\nstatus: accepted\n\
            status_since: 2026-12-01\ncreated: 2026-12-01\n---\nBody.\n";
        let (_tmp, root) = opted_in(&[
            ("docs/boxes/knowledge/adr/readme.md", README),
            ("docs/boxes/knowledge/adr/2026-12-01-first.md", ENTRY),
        ]);

        // 1. Fallback when no derived.db exists yet: one open probe, reused by fallback.
        READONLY_OPENS.with(|n| n.set(0));
        let out = show(&root, "knowledge/adr", &["2026-12-01-first".into()], true).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            READONLY_OPENS.with(|n| n.get()),
            1,
            "show without derived.db must open the index once"
        );

        // 2. Fast path with fresh derived.db: one open.
        drop(open_fresh(&root).unwrap());
        READONLY_OPENS.with(|n| n.set(0));
        let out = show(&root, "knowledge/adr", &["2026-12-01-first".into()], true).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            READONLY_OPENS.with(|n| n.get()),
            1,
            "show fast path must open the index once"
        );

        // 3. Fallback when entry is unindexed in derived.db (gitignored file): fast path returns
        //    None, fallback reuses the SAME RepoGraph IndexReads handle -> still only 1 open!
        std::fs::write(
            root.join(".gitignore"),
            format!(
                "{}\ndocs/boxes/knowledge/adr/2026-12-02-unindexed.md\n",
                crate::librarian::derived::guard::IGNORE_LINE
            ),
        )
        .unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-02-unindexed.md"),
            "---\nentry_kind: decision\ntitle: Unindexed\nstatus: accepted\n\
             status_since: 2026-12-02\ncreated: 2026-12-02\n---\nIgnored.\n",
        )
        .unwrap();
        drop(open_fresh(&root).unwrap());
        READONLY_OPENS.with(|n| n.set(0));
        let out = show(
            &root,
            "knowledge/adr",
            &["2026-12-02-unindexed".into()],
            true,
        )
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            READONLY_OPENS.with(|n| n.get()),
            1,
            "show falling back on an unindexed entry must NOT open the index twice"
        );
    }
}
