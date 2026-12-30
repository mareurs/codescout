//! The read verbs `decisions` and `timeline`, per box (`codescout box <key> decisions`) and at the
//! root over every box (`codescout box decisions`), and the count the open view shows.
//!
//! The judgements are `lifecycle::timeline` (pure); the files, git and the working tree are
//! `lifecycle::timeline::load`. This module parses the arguments, draws the lines and the JSON, and
//! hashes each anchor target once per call. A read writes nothing, and its `--json` holds no
//! timestamp, no absolute path and no map-order dependence: two runs on one clean tree print the
//! same bytes.
//!
//! A refusal is a `NOT SHOWN — <reason>` line with exit 2, as the other read verbs print one. An
//! error of the loaders (no git, the root is not the top level of a checkout, an unknown box) is
//! returned as an error, which the dispatcher prints the same way.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use serde_json::{json, Value};

use super::core::CORE;
use super::read::{clipped, with_notes, without_json};
use crate::cli::hot_view::{not_shown, Outcome};
use crate::librarian::identity::key::{folder_of, Key};
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::address::{Address, CollectionPath};
use crate::librarian::lifecycle::anchor::AnchorTarget;
use crate::librarian::lifecycle::box_folder::{boxes_dir_problem, unlisted_folders};
use crate::librarian::lifecycle::collection::{load_collection_lenient, readme_schema};
use crate::librarian::lifecycle::entry::{parse_date, EntryMeta};
use crate::librarian::lifecycle::layout::{place, Role};
use crate::librarian::lifecycle::schema::Lifetime;
use crate::librarian::lifecycle::timeline as judge;
use crate::librarian::lifecycle::timeline::load::{self, AnchorState, Doc, DocSet};
use crate::librarian::lifecycle::timeline::{Ended, Item, ItemKind, Reason, State};

/// The kinds of the history verbs and of the all-box view: a decision is the only kind with a
/// dated chain of supersessions.
const DECISIONS: [&str; 1] = [load::DECISION_KIND];

/// The most decisions a refusal to choose lists.
const TIE_LIST: usize = 8;

/// The `schema_version` of the JSON of `decisions` (with and without `--at`) and `timeline`.
/// External consumers rely on this versioned JSON contract. Raise it when a key is removed or
/// renamed, or its type or meaning changes; a new key does not raise it.
/// `the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys` pins the
/// key sets, so a change of shape fails until someone makes that choice.
const READ_SCHEMA_VERSION: u64 = super::READ_SCHEMA_VERSION;

/// The usage line of the core verb `verb`, from the table the card and `help` are built on.
fn usage(verb: &str) -> &'static str {
    CORE.iter().find(|v| v.name == verb).map_or("", |v| v.usage)
}

fn day(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

// ---- arguments -------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verb {
    Decisions,
    Timeline,
}

impl Verb {
    fn name(self) -> &'static str {
        match self {
            Verb::Decisions => "decisions",
            Verb::Timeline => "timeline",
        }
    }
}

/// What a call asked for. `at` and `judged` belong to `decisions`, `since` and `entry` to `timeline`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Opts {
    at: Option<NaiveDate>,
    judged: bool,
    since: Option<NaiveDate>,
    entry: Option<String>,
}

/// The value of `flag` for `parse_args`: the text after the `=` of `--flag=value`, or else the next
/// argument, unless that is a flag of its own (it is left for the loop). `None` when there is none.
fn flag_value<'a>(
    inline: Option<&'a str>,
    rest: &mut std::iter::Peekable<std::slice::Iter<'a, String>>,
) -> Option<&'a str> {
    match inline {
        Some(value) => Some(value),
        None => rest.next_if(|w| !w.starts_with("--")).map(String::as_str),
    }
}

/// A date, `YYYY-MM-DD` only (a day, not an instant).
fn date_value(verb: Verb, flag: &str, text: &str) -> Result<NaiveDate, String> {
    parse_date(text).ok_or_else(|| {
        format!(
            "`{flag}` takes a date as YYYY-MM-DD (a day, not a time), not {text:?}; usage: {}",
            usage(verb.name())
        )
    })
}

/// The arguments after the verb (without `--json`) and the notes for what was read differently from
/// how it was written: a flag given twice keeps its last value, a flag with no value is ignored, and
/// an argument that is none of the flags of the verb is ignored. The refusal is a date that is no
/// `YYYY-MM-DD` and an empty `--entry`: there is no day or decision to read.
fn parse_args(verb: Verb, args: &[String]) -> Result<(Opts, Vec<String>), String> {
    let mut out = Opts::default();
    let mut notes = Vec::new();
    let mut rest = args.iter().peekable();
    // Store a value in `slot`; a second one replaces the first and the note says which was used.
    fn twice<T>(slot: &mut Option<T>, new: T, flag: &str, shown: &str, notes: &mut Vec<String>) {
        if slot.replace(new).is_some() {
            notes.push(format!(
                "`{flag}` was given twice; used the last, {}",
                super::read::clipped(shown)
            ));
        }
    }
    while let Some(arg) = rest.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ => (arg.as_str(), None),
        };
        match (verb, flag) {
            (Verb::Decisions, "--at") => match flag_value(inline, &mut rest) {
                Some(text) => twice(
                    &mut out.at,
                    date_value(verb, flag, text)?,
                    flag,
                    text,
                    &mut notes,
                ),
                None => notes.push(format!("`{flag}` had no value; ignored")),
            },
            (Verb::Decisions, "--judged") => {
                if let Some(v) = inline {
                    notes.push(format!(
                        "ignored value {v:?} on `--judged`: `--judged` takes no value"
                    ));
                }
                out.judged = true;
            }
            (Verb::Timeline, "--since") => match flag_value(inline, &mut rest) {
                Some(text) => twice(
                    &mut out.since,
                    date_value(verb, flag, text)?,
                    flag,
                    text,
                    &mut notes,
                ),
                None => notes.push(format!("`{flag}` had no value; ignored")),
            },
            (Verb::Timeline, "--entry") => match flag_value(inline, &mut rest) {
                Some(wanted) if wanted.trim().is_empty() => {
                    return Err(format!(
                        "`--entry` needs a decision key or a fragment of one; usage: {}",
                        usage(verb.name())
                    ));
                }
                Some(wanted) => twice(&mut out.entry, wanted.to_string(), flag, wanted, &mut notes),
                None => notes.push(format!("`{flag}` had no value; ignored")),
            },
            _ => notes.push(format!(
                "ignored {}: `{}` takes {}",
                super::read::clipped(arg),
                verb.name(),
                match verb {
                    Verb::Decisions => "--at YYYY-MM-DD and --judged",
                    Verb::Timeline => "--since YYYY-MM-DD and --entry <decision>",
                }
            )),
        }
    }
    Ok((out, notes))
}

// ---- the decisions of a box ---------------------------------------------------------------------

/// An entry of the set that its box judges, with its parsed entry.
pub(super) struct Held<'a> {
    pub(super) doc: &'a Doc,
    pub(super) meta: &'a EntryMeta,
}

/// The judged entries of one box: every entry of the kinds `box_views` is given in its folder, archived ones included,
/// newest `created` first and the key as the tie-break (the order `list` uses).
pub(super) struct BoxView<'a> {
    pub(super) key: CollectionPath,
    pub(super) dir: String,
    pub(super) held: Vec<Held<'a>>,
}

/// The box a call is about: its key and its folder.
pub(super) type Only = (CollectionPath, String);

/// The boxes of `set` that hold an entry of one of `kinds`, by folder; with `only`, that box alone,
/// present even when it holds none (a box with no such entry still answers). The history verbs and
/// the all-box view pass [`DECISIONS`]; `decisions` of one box passes the kinds the box judges.
pub(super) fn box_views<'a>(
    set: &'a DocSet,
    only: Option<&Only>,
    kinds: &[&str],
) -> Vec<BoxView<'a>> {
    let mut views: BTreeMap<String, BoxView<'a>> = BTreeMap::new();
    if let Some((key, dir)) = only {
        views.insert(
            dir.clone(),
            BoxView {
                key: key.clone(),
                dir: dir.clone(),
                held: Vec::new(),
            },
        );
    }
    for doc in set.docs.values() {
        let (Some(meta), Some(place)) = (&doc.meta, &doc.placement) else {
            continue;
        };
        if !kinds.contains(&meta.entry_kind.as_str()) || place.role != Role::Entry {
            continue;
        }
        if only.is_some_and(|(_, dir)| *dir != place.collection_dir) {
            continue;
        }
        views
            .entry(place.collection_dir.clone())
            .or_insert_with(|| BoxView {
                key: place.address.collection.clone(),
                dir: place.collection_dir.clone(),
                held: Vec::new(),
            })
            .held
            .push(Held { doc, meta });
    }
    let mut out: Vec<BoxView<'a>> = views.into_values().collect();
    for view in &mut out {
        view.held.sort_by(|a, b| {
            b.meta
                .created
                .cmp(&a.meta.created)
                .then_with(|| a.doc.key.cmp(&b.doc.key))
        });
    }
    out
}

/// Like [`box_views`] at root with `--judged`: consults each collection's declared `judged()`
/// kinds (`decision`, `law`, `gotcha`, `memory`, `fragment`, etc.) so every normative collection
/// participates.
fn box_views_judged<'a>(root: &Path, set: &'a DocSet, only: Option<&Only>) -> Vec<BoxView<'a>> {
    let mut judged_by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut views: BTreeMap<String, BoxView<'a>> = BTreeMap::new();
    if let Some((key, dir)) = only {
        views.insert(
            dir.clone(),
            BoxView {
                key: key.clone(),
                dir: dir.clone(),
                held: Vec::new(),
            },
        );
    }
    for doc in set.docs.values() {
        let (Some(meta), Some(place)) = (&doc.meta, &doc.placement) else {
            continue;
        };
        if place.role != Role::Entry {
            continue;
        }
        if only.is_some_and(|(_, dir)| *dir != place.collection_dir) {
            continue;
        }
        let kinds = judged_by_dir
            .entry(place.collection_dir.clone())
            .or_insert_with(|| {
                readme_schema(root, &place.address)
                    .map(|s| s.judged().into_iter().map(str::to_owned).collect())
                    .unwrap_or_else(|| vec![load::DECISION_KIND.to_owned()])
            });
        if !kinds.iter().any(|k| k == &meta.entry_kind) {
            continue;
        }
        views
            .entry(place.collection_dir.clone())
            .or_insert_with(|| BoxView {
                key: place.address.collection.clone(),
                dir: place.collection_dir.clone(),
                held: Vec::new(),
            })
            .held
            .push(Held { doc, meta });
    }
    let mut out: Vec<BoxView<'a>> = views.into_values().collect();
    for view in &mut out {
        view.held.sort_by(|a, b| {
            b.meta
                .created
                .cmp(&a.meta.created)
                .then_with(|| a.doc.key.cmp(&b.doc.key))
        });
    }
    out
}

/// Remember what each anchor target hashed to, so one call hashes a target once however many
/// decisions cite it (`assess` judges a decision again for each decision that rests on it).
pub(super) fn memoised<'a>(
    inner: impl Fn(&AnchorTarget) -> AnchorState + 'a,
) -> impl Fn(&AnchorTarget) -> AnchorState + 'a {
    let seen: RefCell<BTreeMap<String, AnchorState>> = RefCell::new(BTreeMap::new());
    move |target| {
        let key = target.to_string();
        if let Some(hit) = seen.borrow().get(&key) {
            return hit.clone();
        }
        let state = inner(target);
        seen.borrow_mut().insert(key, state.clone());
        state
    }
}

/// A judged entry (`in_force` or `proposed`).
struct Line {
    key: String,
    /// The entry kind: `decision`, or another kind the box judges (`law`, `memory`, `fragment`).
    kind: String,
    status: String,
    title: String,
    /// First prose sentence of the entry body, when readable.
    summary: Option<String>,
    created: NaiveDate,
    status_since: NaiveDate,
    path: String,
    scope: &'static str,
    state: State,
    /// Local keys cited on `**Rests on:**` (or inverse `Supports`) lines.
    rests_on: Vec<String>,
    /// Local keys cited on `**Supersedes:**` lines (decisions only; empty for other kinds).
    supersedes: Vec<String>,
    /// Symmetric `conflicts_with` targets across the KG.
    conflicts: Vec<String>,
    /// Subset of `conflicts` where both sides are currently `in_force`.
    active_conflicts: Vec<String>,
    /// Facts that are not reasons: a supersession written whose target is still in force.
    notes: Vec<String>,
}

/// One box in the answer of `decisions`.
struct BoxReport {
    key: String,
    dir: String,
    scope: &'static str,
    in_force: Vec<Line>,
    proposed: Vec<Line>,
    hidden: usize,
}

impl BoxReport {
    fn suspect(&self) -> usize {
        self.in_force
            .iter()
            .filter(|l| matches!(l.state, State::Suspect(_)))
            .count()
    }

    fn conflicts(&self) -> usize {
        self.in_force
            .iter()
            .filter(|l| !l.active_conflicts.is_empty())
            .count()
    }
}

/// How `h` stands against the working tree: every judged kind (`decision`, `law`, `memory`,
/// `fragment`, etc.) participates in anchor checks and multi-hop citation `SUSPECT` assessment.
pub(super) fn judge_held(
    set: &DocSet,
    h: &Held<'_>,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> State {
    judge::assess(set, h.doc, hash)
}

/// The decisions that `h` supersedes and that are still in force. Only a decision supersedes.
pub(super) fn live_supersessions(set: &DocSet, h: &Held<'_>) -> Vec<Key> {
    if h.meta.entry_kind == load::DECISION_KIND {
        judge::supersedes_target_live(set, h.doc)
    } else {
        Vec::new()
    }
}

fn scope_of_dir(root: Option<&Path>, dir: &str) -> &'static str {
    let Some(root) = root else {
        return "ledger";
    };
    let readme_rel = format!("{dir}/readme.md");
    let Some(Ok(placed)) = place(&readme_rel) else {
        return "ledger";
    };
    match readme_schema(root, &placed.address).map(|s| s.lifetime) {
        Some(Lifetime::Stream) => "staging",
        _ => "ledger",
    }
}

/// The entries in force and proposed of each box, judged against the working tree through `hash`.
#[cfg(test)]
fn reports(
    set: &DocSet,
    views: &[BoxView<'_>],
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<BoxReport> {
    reports_in(None, set, views, hash)
}

/// Like [`reports`], also reading each entry's first-sentence `summary` and collection `scope`
/// from `root` when given.
fn reports_in(
    root: Option<&Path>,
    set: &DocSet,
    views: &[BoxView<'_>],
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<BoxReport> {
    views
        .iter()
        .map(|view| {
            let scope = scope_of_dir(root, &view.dir);
            let build_line = |h: &Held<'_>, assess_state: bool| -> Line {
                let is_decision = h.meta.entry_kind == load::DECISION_KIND;
                let summary = root.and_then(|r| {
                    super::read::read_entry_body_and_bytes(r, &h.doc.rel_path)
                        .1
                        .as_deref()
                        .and_then(super::read::first_sentence)
                });
                let conflicts: Vec<String> = judge::conflicts_with(set, h.doc)
                    .into_iter()
                    .map(|k| k.to_string())
                    .collect();
                let active_conflicts: Vec<String> = if assess_state {
                    judge::active_conflicts(set, h.doc)
                        .into_iter()
                        .map(|k| k.to_string())
                        .collect()
                } else {
                    Vec::new()
                };
                let state = if assess_state {
                    judge_held(set, h, hash)
                } else if h.meta.anchors.is_empty() {
                    State::Unanchored
                } else {
                    judge::assess_anchors(h.meta, hash)
                };
                Line {
                    key: h.doc.key.to_string(),
                    kind: h.meta.entry_kind.clone(),
                    status: h.meta.status.clone(),
                    title: h.meta.title.clone(),
                    summary,
                    created: h.meta.created,
                    status_since: h.meta.status_since,
                    path: h.doc.rel_path.clone(),
                    scope,
                    state,
                    rests_on: judge::rests_on_in(set, h.doc)
                        .into_iter()
                        .map(|k| k.to_string())
                        .collect(),
                    supersedes: if is_decision {
                        judge::supersedes(h.doc)
                            .into_iter()
                            .map(|k| k.to_string())
                            .collect()
                    } else {
                        Vec::new()
                    },
                    conflicts,
                    active_conflicts,
                    notes: live_supersessions(set, h)
                        .iter()
                        .map(|old| format!("supersedes [[{old}]], which is still in force"))
                        .collect(),
                }
            };
            let in_force: Vec<Line> = view
                .held
                .iter()
                .filter(|h| judge::in_force(h.meta))
                .map(|h| build_line(h, true))
                .collect();
            let proposed: Vec<Line> = view
                .held
                .iter()
                .filter(|h| judge::is_proposed(h.meta))
                .map(|h| build_line(h, false))
                .collect();
            BoxReport {
                key: view.key.to_string(),
                dir: view.dir.clone(),
                scope,
                hidden: view
                    .held
                    .len()
                    .saturating_sub(in_force.len() + proposed.len()),
                in_force,
                proposed,
            }
        })
        .collect()
}

fn state_word(state: &State) -> &'static str {
    match state {
        State::Fresh => "fresh",
        State::Unanchored => "unanchored",
        State::Suspect(_) => "suspect",
    }
}

fn json_state_of(line: &Line, is_proposed: bool) -> &'static str {
    if is_proposed {
        "proposed"
    } else if !line.active_conflicts.is_empty() {
        "conflict"
    } else {
        state_word(&line.state)
    }
}

/// What follows `[[key]] ` in a line of `decisions` for an entry of `kind`: nothing for a decision,
/// `(<kind>) ` for any other kind a box judges.
fn kind_marker(kind: &str) -> String {
    if kind == load::DECISION_KIND {
        String::new()
    } else {
        format!("({kind}) ")
    }
}

/// The text of `decisions`: per box one header and one line per entry in force (plus proposed
/// entries when present), the conflicts, reasons and notes of an entry indented under it.
fn decisions_text(boxes: &[BoxReport]) -> String {
    if boxes.is_empty() {
        return "decisions: no box holds a decision\n".to_string();
    }
    let mut out = String::new();
    let mut anchor_changed = false;
    for (i, b) in boxes.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut counts = format!("{} in force", b.in_force.len());
        if !b.proposed.is_empty() {
            counts.push_str(&format!(", {} proposed", b.proposed.len()));
        }
        counts.push_str(&format!(", {} suspect", b.suspect()));
        if b.conflicts() > 0 {
            counts.push_str(&format!(", {}", plural(b.conflicts(), "conflict")));
        }
        counts.push_str(&format!(
            ", {} hidden (superseded, dropped or promoted)",
            b.hidden
        ));
        out.push_str(&format!("decisions: {} ({}): {counts}\n", b.key, b.dir));
        for line in &b.in_force {
            let label = if !line.active_conflicts.is_empty() {
                "CONFLICT"
            } else {
                state_word(&line.state)
            };
            out.push_str(&format!(
                "- [[{}]] {}{} since {}, {}: {}\n",
                line.key,
                kind_marker(&line.kind),
                line.status,
                line.status_since,
                label,
                clipped(&line.title)
            ));
            for other in &line.active_conflicts {
                out.push_str(&format!("    conflicts with [[{other}]] (both in force)\n"));
            }
            if let State::Suspect(reasons) = &line.state {
                for reason in reasons {
                    anchor_changed |= matches!(reason, Reason::AnchorChanged { .. });
                    out.push_str(&format!("    {reason}\n"));
                }
            }
            for note in &line.notes {
                out.push_str(&format!("    {note}\n"));
            }
        }
        for line in &b.proposed {
            out.push_str(&format!(
                "- [[{}]] {}proposed since {}: {}\n",
                line.key,
                kind_marker(&line.kind),
                line.status_since,
                clipped(&line.title)
            ));
            for other in &line.conflicts {
                out.push_str(&format!("    conflicts with [[{other}]]\n"));
            }
        }
    }
    if anchor_changed {
        // The order is the one `reaffirm` enforces: it hashes the committed file, so the change
        // is committed first.
        out.push_str(&format!(
            "next, for a changed anchor: commit the file, then refresh existing anchors with \
             {} <box> reaffirm <entry> --text reason - (stdin says what changed; it is \
             kept, dated, under Reaffirmed)\n",
            super::box_command()
        ));
    }
    out
}

fn key_json(key: &Key) -> Value {
    json!(key.as_str())
}

/// One reason as JSON: its `kind` (a stable word), the facts it names, and its `text` as the text
/// view prints it.
fn reason_json(reason: &Reason) -> Value {
    let text = reason.to_string();
    match reason {
        Reason::AnchorChanged { target, .. } => {
            json!({"kind": "anchor_changed", "target": target, "text": text})
        }
        Reason::AnchorGone { target, why } => {
            json!({"kind": "anchor_gone", "target": target, "why": why, "text": text})
        }
        Reason::RestsOnEnded { key, how } => {
            let how = match how {
                Ended::SupersededBy(by) => {
                    json!({"how": "superseded", "by": by.as_ref().map(key_json)})
                }
                Ended::Dropped => json!({"how": "dropped"}),
                Ended::PromotedTo(to) => {
                    json!({"how": "promoted", "to": to.as_ref().map(key_json)})
                }
                Ended::Closed(date) => json!({"how": "closed", "closed": day(*date)}),
            };
            json!({"kind": "rests_on_ended", "key": key_json(key), "ended": how, "text": text})
        }
        Reason::RestsOnAmbiguous { key, count } => {
            json!({"kind": "rests_on_ambiguous", "key": key_json(key), "count": count, "text": text})
        }
        Reason::RestsOnMissing { key } => {
            json!({"kind": "rests_on_missing", "key": key_json(key), "text": text})
        }
        Reason::RestsOnUnreadable { key, why } => {
            json!({"kind": "rests_on_unreadable", "key": key_json(key), "why": why, "text": text})
        }
        Reason::RestsOnSuspect {
            rel,
            key,
            via,
            cause,
        } => {
            let chain: Vec<Value> = std::iter::once(key)
                .chain(via.iter())
                .map(key_json)
                .collect();
            json!({
                "kind": "rests_on_suspect",
                "rel": rel.as_str(),
                "key": key_json(key),
                "chain": chain,
                "cause": cause,
                "text": text,
            })
        }
    }
}

fn line_json(l: &Line, is_proposed: bool) -> Value {
    let reasons: Vec<Value> = match &l.state {
        State::Suspect(rs) => rs.iter().map(reason_json).collect(),
        _ => Vec::new(),
    };
    json!({
        "key": l.key,
        "kind": l.kind,
        "status": l.status,
        "title": l.title,
        "summary": l.summary,
        "created": day(l.created),
        "status_since": day(l.status_since),
        "path": l.path,
        "scope": l.scope,
        "state": json_state_of(l, is_proposed),
        "reasons": reasons,
        "rests_on": l.rests_on,
        "supersedes": l.supersedes,
        "conflicts": l.conflicts,
        "notes": l.notes,
    })
}

/// The JSON of `decisions` without `--at` (`READ_SCHEMA_VERSION = 2`): separates `proposed` from
/// `in_force`, includes `scope` (`"ledger"` vs `"staging"`) and `conflicts`.
fn decisions_json(boxes: &[BoxReport], gaps: &Gaps) -> Value {
    let boxes: Vec<Value> = boxes
        .iter()
        .map(|b| {
            let decisions: Vec<Value> = b.in_force.iter().map(|l| line_json(l, false)).collect();
            let proposed: Vec<Value> = b.proposed.iter().map(|l| line_json(l, true)).collect();
            json!({
                "key": b.key,
                "dir": b.dir,
                "scope": b.scope,
                "in_force": b.in_force.len(),
                "proposed": proposed,
                "suspect": b.suspect(),
                "conflicts": b.conflicts(),
                "hidden": b.hidden,
                "decisions": decisions,
            })
        })
        .collect();
    json!({"schema_version": READ_SCHEMA_VERSION, "shown": true, "verb": "decisions", "at": null, "boxes": boxes, "unparsed": gaps.unparsed, "unread": gaps.unread})
}

/// A decision that was in force on a date.
struct AtLine {
    key: String,
    title: String,
    created: NaiveDate,
    path: String,
}

struct AtBox {
    key: String,
    dir: String,
    in_force: Vec<AtLine>,
}

/// The decisions that were in force on `date` in each box: `created` on or before it and not left
/// force on or before it. No fresh or suspect state: that judges the working tree as it is now.
fn at_reports(
    set: &DocSet,
    views: &[BoxView<'_>],
    only: Option<&Only>,
    date: NaiveDate,
) -> Vec<AtBox> {
    let filter: Option<Vec<String>> = only.map(|(_, dir)| vec![dir.clone()]);
    let keys = judge::in_force_at(set, filter.as_deref(), date);
    views
        .iter()
        .map(|view| AtBox {
            key: view.key.to_string(),
            dir: view.dir.clone(),
            in_force: view
                .held
                .iter()
                .filter(|h| keys.contains(&h.doc.key))
                .map(|h| AtLine {
                    key: h.doc.key.to_string(),
                    title: h.meta.title.clone(),
                    created: h.meta.created,
                    path: h.doc.rel_path.clone(),
                })
                .collect(),
        })
        .collect()
}

fn at_text(boxes: &[AtBox], date: NaiveDate) -> String {
    if boxes.is_empty() {
        return "decisions: no box holds a decision\n".to_string();
    }
    let mut out = String::new();
    for (i, b) in boxes.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "decisions: {} ({}) on {}: {} in force\n",
            b.key,
            b.dir,
            day(date),
            b.in_force.len()
        ));
        for line in &b.in_force {
            out.push_str(&format!(
                "- [[{}]] created {}: {}\n",
                line.key,
                day(line.created),
                clipped(&line.title)
            ));
        }
    }
    out
}

/// The JSON of `decisions --at`: `{"schema_version", "shown", "verb", "at", "boxes": [{"key", "dir", "in_force",
/// "decisions": [{"key", "title", "created", "path"}]}], "unparsed", "unread"}` (the last two: [`Gaps`]).
fn at_json(boxes: &[AtBox], date: NaiveDate, gaps: &Gaps) -> Value {
    let boxes: Vec<Value> = boxes
        .iter()
        .map(|b| {
            let decisions: Vec<Value> = b
                .in_force
                .iter()
                .map(|l| {
                    json!({
                        "key": l.key,
                        "title": l.title,
                        "created": day(l.created),
                        "path": l.path,
                    })
                })
                .collect();
            json!({
                "key": b.key,
                "dir": b.dir,
                "in_force": b.in_force.len(),
                "decisions": decisions,
            })
        })
        .collect();
    json!({"schema_version": READ_SCHEMA_VERSION, "shown": true, "verb": "decisions", "at": day(date), "boxes": boxes, "unparsed": gaps.unparsed, "unread": gaps.unread})
}

// ---- loading -------------------------------------------------------------------------------------

/// The documents a call reads, the box it is about (`None`: every box) and the kinds that box judges
/// (`decision` alone for every box). `whole` loads every box even for one key: a chain that crosses
/// boxes needs documents the box itself does not cite.
fn load_scope(
    graph: &RepoGraph,
    key: Option<&str>,
    whole: bool,
) -> Result<(DocSet, Option<Only>, Vec<String>)> {
    let mut kinds: Vec<String> = DECISIONS.iter().map(|k| k.to_string()).collect();
    let only = match key {
        Some(key) => {
            let loaded = load_collection_lenient(graph.root(), key)?;
            kinds = loaded
                .schema()
                .judged()
                .into_iter()
                .map(String::from)
                .collect();
            Some((loaded.address.collection.clone(), loaded.dir.clone()))
        }
        None => None,
    };
    let set = match &only {
        Some((_, dir)) if !whole => load::load_for_box(graph, std::slice::from_ref(dir))?,
        _ => load::load_all_decision_boxes(graph)?,
    };
    Ok((set, only, kinds))
}

/// The entry files that a call reached and could not read as entries, in the shape of
/// `box <address> list --json`: `unparsed` holds paths, `unread` holds `{path, reason}`. Any of
/// them may be a decision that the answer does not list. A call over every box names those of
/// every collection, whatever kinds it holds: the kind of a file that does not parse is unknown.
/// Its `unread` also holds the folders that no reader enters (`Unlisted::closed`), because the git
/// listing the call reads leaves them out without a word.
#[derive(Default)]
struct Gaps {
    unparsed: Vec<String>,
    unread: Vec<Value>,
}

impl Gaps {
    /// The gaps of `set`, read at `root`, in the box `only` (`None`: in every box). A document that the box cites
    /// from another box is loaded too, and is not a gap of this one.
    fn of(root: &Path, set: &DocSet, only: Option<&Only>) -> Gaps {
        let here = |path: &String| only.is_none_or(|(_, dir)| folder_of(path) == *dir);
        let folders = match only {
            Some(_) => Vec::new(),
            None => unlisted_folders(root),
        };
        Gaps {
            unparsed: set.unparsed.iter().filter(|p| here(p)).cloned().collect(),
            unread: set
                .unread
                .iter()
                .filter(|(p, _)| here(p))
                .map(|(path, reason)| json!({"path": path, "reason": reason}))
                .chain(
                    folders
                        .iter()
                        .filter(|u| u.closed)
                        .map(|u| json!({"path": u.dir(), "reason": u.why})),
                )
                .collect(),
        }
    }
}

fn outcome(json: bool, value: Value, text: String) -> Outcome {
    Outcome {
        code: 0,
        stdout: if json { format!("{value}\n") } else { text },
    }
}

/// `decisions`: the decisions in force of the box `key` (`None`: of every box, archived streams
/// included), each fresh, suspect with its reasons, or unanchored, then the count of decisions
/// hidden because they were superseded, dropped or promoted. `--at YYYY-MM-DD` lists what was in
/// force on that date instead. The working tree is read, never written.
pub fn decisions(
    graph: &RepoGraph,
    key: Option<&str>,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let root = graph.root();
    let (args, json) = without_json(args, json);
    let (opts, notes) = match parse_args(Verb::Decisions, &args) {
        Ok(parsed) => parsed,
        Err(why) => return Ok(not_shown(json, &why)),
    };
    if let Some(why) = boxes_dir_problem(root) {
        return Ok(not_shown(json, &why));
    }
    let out = (|| -> Result<Outcome> {
        let (set, only, kinds) = load_scope(graph, key, false)?;
        let gaps = Gaps::of(root, &set, only.as_ref());
        if let Some(date) = opts.at {
            // History is decision-only: what was in force on a date is a chain of decisions.
            let views = box_views(&set, only.as_ref(), &DECISIONS);
            let boxes = at_reports(&set, &views, only.as_ref(), date);
            return Ok(outcome(
                json,
                at_json(&boxes, date, &gaps),
                at_text(&boxes, date),
            ));
        }
        let views = if only.is_none() && opts.judged {
            box_views_judged(root, &set, only.as_ref())
        } else {
            let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
            box_views(&set, only.as_ref(), &kinds)
        };
        let hasher = load::WorktreeHasher::new(root);
        let hash = memoised(|target| hasher.hash(target));
        let boxes = reports_in(Some(root), &set, &views, &hash);
        Ok(outcome(
            json,
            decisions_json(&boxes, &gaps),
            decisions_text(&boxes),
        ))
    })()?;
    Ok(with_notes(out, &notes, json))
}

// ---- the history ---------------------------------------------------------------------------------

/// What a history line says, with the box of a successor resolved.
enum What {
    Created {
        status: String,
    },
    Changed {
        from: String,
        to: String,
    },
    Confirmed {
        status: String,
    },
    Edited {
        field: String,
    },
    SupersededBy {
        by: String,
        /// Where the successor sits; `None` when `by` names no one decision.
        by_address: Option<Address>,
    },
}

struct Row {
    date: NaiveDate,
    key: String,
    address: Address,
    title: Option<String>,
    summary: Option<String>,
    what: What,
}

impl Row {
    fn of(root: Option<&Path>, set: &DocSet, item: &Item) -> Row {
        let what = match &item.kind {
            ItemKind::Created { status } => What::Created {
                status: status.clone(),
            },
            ItemKind::Changed { from, to } => What::Changed {
                from: from.clone(),
                to: to.clone(),
            },
            ItemKind::Confirmed { status } => What::Confirmed {
                status: status.clone(),
            },
            ItemKind::Edited { field } => What::Edited {
                field: field.clone(),
            },
            ItemKind::SupersededBy { by } => What::SupersededBy {
                by: by.to_string(),
                by_address: set
                    .decision_of(by)
                    .and_then(|d| d.placement.as_ref())
                    .map(|p| p.address.clone()),
            },
        };
        let doc = set.decision_of(&item.key);
        let title = doc.and_then(|d| d.meta.as_ref()).map(|m| m.title.clone());
        let summary = root.and_then(|r| {
            let rel = &doc?.rel_path;
            super::read::read_entry_body_and_bytes(r, rel)
                .1
                .as_deref()
                .and_then(super::read::first_sentence)
        });
        Row {
            date: item.date,
            key: item.key.to_string(),
            address: item.address.clone(),
            title,
            summary,
            what,
        }
    }

    fn says(&self) -> String {
        match &self.what {
            // The status the entry was created with; for an entry whose log has no creation item, the first
            // status its log shows, or the one it has now.
            What::Created { status } => format!("created {status}"),
            What::Changed { from, to } => format!("{from} -> {to}"),
            What::Confirmed { status } => format!("confirmed {status}"),
            What::Edited { field } => format!("edited {field}"),
            What::SupersededBy { by, by_address } => match by_address {
                Some(a) => format!("superseded by [[{by}]] ({})", a.collection),
                None => format!("superseded by [[{by}]]"),
            },
        }
    }
}

/// What a `timeline` answer covers.
enum Span {
    Box { key: String, dir: String },
    Everything,
    Chain(Vec<Key>),
}

fn timeline_text(span: &Span, since: Option<NaiveDate>, rows: &[Row]) -> String {
    let scope = match span {
        Span::Box { key, dir } => format!("{key} ({dir})"),
        Span::Everything => "every box".to_string(),
        Span::Chain(keys) => {
            let names: Vec<String> = keys.iter().map(|k| format!("[[{k}]]")).collect();
            format!("chain {}", names.join(" -> "))
        }
    };
    let since = since.map_or(String::new(), |d| format!(" since {}", day(d)));
    let mut out = format!("timeline: {scope}{since}: {}\n", plural(rows.len(), "item"));
    for row in rows {
        out.push_str(&format!(
            "{} [[{}]] ({}) {}\n",
            day(row.date),
            row.key,
            row.address.collection,
            row.says()
        ));
    }
    out
}

/// The JSON of `timeline`: `{"schema_version", "shown", "verb", "scope", "since", "items": [{"date", "key", "box",
/// "kind", …}]}`. `scope` is `{"box", "dir"}` for one box, `{"box": null}` for every box, or
/// `{"chain": [keys, oldest first]}`. An item's `kind` is `created` (`status`), `changed` (`from`,
/// `to`), `confirmed` (`status`), `edited` (`field`) or `superseded_by` (`by`, `by_box`, `by_address`).
/// `box` is the path of the collection below its box, `address` the whole `<box>/<path>`. `unparsed`
/// and `unread` are the [`Gaps`].
fn timeline_json(span: &Span, since: Option<NaiveDate>, rows: &[Row], gaps: &Gaps) -> Value {
    let scope = match span {
        Span::Box { key, dir } => json!({"box": key, "dir": dir}),
        Span::Everything => json!({"box": null}),
        Span::Chain(keys) => json!({"chain": keys.iter().map(key_json).collect::<Vec<_>>()}),
    };
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut item = json!({
                "date": day(row.date),
                "key": row.key,
                "box": row.address.collection.to_string(),
                "address": row.address.to_string(),
                "title": row.title,
                "summary": row.summary,
            });
            let extra = match &row.what {
                What::Created { status } => json!({"kind": "created", "status": status}),
                What::Changed { from, to } => {
                    json!({"kind": "changed", "from": from, "to": to})
                }
                What::Confirmed { status } => json!({"kind": "confirmed", "status": status}),
                What::Edited { field } => json!({"kind": "edited", "field": field}),
                What::SupersededBy { by, by_address } => json!({
                    "kind": "superseded_by",
                    "by": by,
                    "by_box": by_address.as_ref().map(|a| a.collection.to_string()),
                    "by_address": by_address.as_ref().map(ToString::to_string),
                }),
            };
            if let (Value::Object(map), Value::Object(more)) = (&mut item, extra) {
                map.extend(more);
            }
            item
        })
        .collect();
    json!({
        "schema_version": READ_SCHEMA_VERSION,
        "shown": true,
        "verb": "timeline",
        "scope": scope,
        "since": since.map(day),
        "items": items,
        "unparsed": gaps.unparsed,
        "unread": gaps.unread,
    })
}

/// The one decision `wanted` names among the decisions of `views` (the key equal to it, else a
/// key holding it; `[[ ]]` and case are ignored), or the refusal.
fn resolve_entry(views: &[BoxView<'_>], wanted: &str, scope: &str) -> Result<Key, String> {
    let fragment = wanted
        .trim()
        .trim_start_matches("[[")
        .trim_end_matches("]]")
        .to_lowercase();
    let all: Vec<&Held<'_>> = views.iter().flat_map(|v| v.held.iter()).collect();
    let exact: Vec<&Held<'_>> = all
        .iter()
        .copied()
        .filter(|h| h.doc.key.as_str() == fragment)
        .collect();
    let hits: Vec<&Held<'_>> = if exact.is_empty() {
        all.iter()
            .copied()
            .filter(|h| !fragment.is_empty() && h.doc.key.as_str().contains(&fragment))
            .collect()
    } else {
        exact
    };
    match hits.as_slice() {
        [one] => Ok(one.doc.key.clone()),
        [] => Err(format!(
            "no decision matches {wanted:?} among the {} of {scope}; name a decision key, or a fragment of one",
            plural(all.len(), "decision")
        )),
        many => {
            let twin = |h: &Held<'_>| many.iter().filter(|o| o.doc.key == h.doc.key).count() > 1;
            let shown: Vec<String> = many
                .iter()
                .take(TIE_LIST)
                .map(|h| {
                    // Two decisions of one key are told apart by their file and box.
                    let name = match (twin(h), h.doc.placement.as_ref()) {
                        (true, Some(p)) => format!("{} (box {})", h.doc.rel_path, p.address.collection),
                        (true, None) => h.doc.rel_path.clone(),
                        (false, _) => h.doc.key.to_string(),
                    };
                    format!("{name}  {}", clipped(&h.meta.title))
                })
                .collect();
            let more = match many.len().saturating_sub(TIE_LIST) {
                0 => String::new(),
                n => format!("; and {n} more"),
            };
            let remedy = if many.iter().any(|h| twin(h)) {
                "one key names several files: rename one of them so that its key is its own"
            } else {
                "name one by more of its key"
            };
            Err(format!(
                "{wanted:?} fits {} decisions equally well: {}{more}; {remedy}",
                many.len(),
                shown.join("; ")
            ))
        }
    }
}

/// The repo-relative paths of the decisions among the loaded documents that `key` names, in path
/// order, each with the key of its box. A key that a plan or a spec shares names that file too,
/// but a file that is no decision is not listed.
fn decision_paths_named(set: &DocSet, key: &Key) -> Vec<(String, String)> {
    let paths = match set.index.resolve(key) {
        load::Resolution::One(path) => vec![path],
        load::Resolution::Many(paths) => paths,
        load::Resolution::None => Vec::new(),
    };
    paths
        .into_iter()
        .filter_map(|path| set.docs.get(path))
        .filter(|doc| DocSet::is_decision(doc))
        .map(|doc| {
            let collection = doc
                .placement
                .as_ref()
                .map_or_else(|| "-".to_string(), |p| p.address.collection.to_string());
            (doc.rel_path.clone(), collection)
        })
        .collect()
}

/// The refusal of a key that names more than one decision of the loaded documents, with each
/// colliding file and its box. A chain follows one decision, and `judge::chain` stops silently at
/// a key that names two, so the command refuses where the walk would give a wrong answer.
fn refuse_a_shared_key(set: &DocSet, key: &Key) -> Result<(), String> {
    let named = decision_paths_named(set, key);
    if named.len() < 2 {
        return Ok(());
    }
    let files: Vec<String> = named
        .iter()
        .map(|(path, collection)| format!("{path} (box {collection})"))
        .collect();
    Err(format!(
        "the key `{key}` names {} decisions: {}; a chain follows one decision, so rename one of \
         the files so that its key is its own, then repeat the call",
        named.len(),
        files.join(", ")
    ))
}

/// `timeline`: the history of the decisions of the box `key` (`None`: of every box, archived
/// streams included), oldest first, from `--since YYYY-MM-DD` on: one line per `created`, status
/// change or confirmation in an entry's `log`, and per supersession. An entry whose `log` has no
/// creation item (an empty `log` included) gets one `created <status>` line: the first status its
/// `log` shows, or the status it has now when the `log` shows none. `--entry <entry>` follows one
/// decision's chain of predecessors and successors across boxes.
pub fn timeline(
    graph: &RepoGraph,
    key: Option<&str>,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let root = graph.root();
    let (args, json) = without_json(args, json);
    let (opts, notes) = match parse_args(Verb::Timeline, &args) {
        Ok(parsed) => parsed,
        Err(why) => return Ok(not_shown(json, &why)),
    };
    if let Some(why) = boxes_dir_problem(root) {
        return Ok(not_shown(json, &why));
    }
    let out = (|| -> Result<Outcome> {
        let (set, only, _) = load_scope(graph, key, opts.entry.is_some())?;
        // A chain crosses boxes, so a gap in any of them may break it.
        let gaps = Gaps::of(root, &set, only.as_ref().filter(|_| opts.entry.is_none()));
        let (span, items) = match &opts.entry {
            Some(wanted) => {
                let views = box_views(&set, only.as_ref(), &DECISIONS);
                let scope = only
                    .as_ref()
                    .map_or("every box".to_string(), |(k, _)| format!("the box {k}"));
                let entry = match resolve_entry(&views, wanted, &scope) {
                    Ok(entry) => entry,
                    Err(why) => return Ok(not_shown(json, &why)),
                };
                if let Err(why) = refuse_a_shared_key(&set, &entry) {
                    return Ok(not_shown(json, &why));
                }
                let chain = judge::chain(&set, &entry);
                let items: Vec<Item> = judge::items(&set, None, opts.since)
                    .into_iter()
                    .filter(|item| chain.contains(&item.key))
                    .collect();
                (Span::Chain(chain), items)
            }
            None => {
                let filter: Option<Vec<String>> = only.as_ref().map(|(_, dir)| vec![dir.clone()]);
                let span = match &only {
                    Some((k, dir)) => Span::Box {
                        key: k.to_string(),
                        dir: dir.clone(),
                    },
                    None => Span::Everything,
                };
                (span, judge::items(&set, filter.as_deref(), opts.since))
            }
        };
        let rows: Vec<Row> = items
            .iter()
            .map(|item| Row::of(Some(root), &set, item))
            .collect();
        Ok(outcome(
            json,
            timeline_json(&span, opts.since, &rows, &gaps),
            timeline_text(&span, opts.since, &rows),
        ))
    })()?;
    Ok(with_notes(out, &notes, json))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::boxes::judge_fixtures::{anchored, decision, hash_of, law, set};
    use std::cell::Cell;

    fn s(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    fn date(text: &str) -> NaiveDate {
        parse_date(text).unwrap()
    }

    fn path(boxname: &str, key: &str) -> String {
        format!("docs/boxes/{boxname}/{boxname}/{key}.md")
    }

    fn only(key: &str) -> Only {
        (
            CollectionPath::single(Key::parse(key).unwrap()),
            format!("docs/boxes/{key}/{key}"),
        )
    }

    // ---- arguments ----

    #[test]
    fn a_date_is_year_month_day_only_and_a_bad_one_is_refused_with_the_usage() {
        let ok = parse_args(Verb::Decisions, &s(&["--at", "2026-11-10"]))
            .unwrap()
            .0;
        assert_eq!(ok.at, Some(date("2026-11-10")));
        let inline = parse_args(Verb::Decisions, &s(&["--at=2026-11-10"]))
            .unwrap()
            .0;
        assert_eq!(inline.at, Some(date("2026-11-10")));
        let since = parse_args(Verb::Timeline, &s(&["--since", "2026-11-10"]))
            .unwrap()
            .0;
        assert_eq!(since.since, Some(date("2026-11-10")));
        for bad in [
            "2026-13-01",
            "2026-8-1",
            "11/10",
            "2026-11-10T00:00",
            "today",
            "",
        ] {
            let why = parse_args(Verb::Decisions, &s(&["--at", bad])).unwrap_err();
            assert!(why.contains("YYYY-MM-DD"), "{bad:?}: {why}");
            assert!(
                why.contains("codescout box [<key>] decisions"),
                "usage: {why}"
            );
        }
    }

    #[test]
    fn a_flag_without_its_value_and_an_unknown_argument_are_ignored_with_a_note() {
        // Only what has no reading is refused: an empty decision to follow.
        let why = parse_args(Verb::Timeline, &s(&["--entry", " "])).unwrap_err();
        assert!(why.contains("usage: codescout box [<key>] "), "{why}");
        // A flag with no value, a flag of the other verb and a loose word are ignored with a note.
        for (verb, args, note) in [
            (
                Verb::Decisions,
                s(&["--at"]),
                "`--at` had no value; ignored",
            ),
            (
                Verb::Timeline,
                s(&["--since"]),
                "`--since` had no value; ignored",
            ),
            (
                Verb::Timeline,
                s(&["--entry"]),
                "`--entry` had no value; ignored",
            ),
            (
                Verb::Decisions,
                s(&["--since", "2026-11-10"]),
                "ignored --since: `decisions` takes --at YYYY-MM-DD",
            ),
            (
                Verb::Timeline,
                s(&["--at", "2026-11-10"]),
                "ignored --at: `timeline` takes --since YYYY-MM-DD and --entry <decision>",
            ),
            (
                Verb::Decisions,
                s(&["extra"]),
                "ignored extra: `decisions` takes --at YYYY-MM-DD",
            ),
        ] {
            let (opts, notes) = parse_args(verb, &args).unwrap();
            assert_eq!(opts, Opts::default(), "{args:?}");
            assert!(
                notes.iter().any(|n| n.starts_with(note)),
                "{args:?}: {notes:?}"
            );
        }
        let (t, notes) = parse_args(
            Verb::Timeline,
            &s(&["--entry", "a", "--since", "2026-11-01"]),
        )
        .unwrap();
        assert_eq!(t.entry.as_deref(), Some("a"));
        assert_eq!(t.since, Some(date("2026-11-01")));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn a_flag_given_twice_keeps_the_last_and_another_flag_is_never_taken_as_a_value() {
        // A repeat keeps the last value, and the note says which: nothing is dropped without a word.
        let (o, n) = parse_args(
            Verb::Decisions,
            &s(&["--at", "2026-11-01", "--at", "2026-11-20"]),
        )
        .unwrap();
        assert_eq!(o.at, Some(date("2026-11-20")));
        assert_eq!(n, ["`--at` was given twice; used the last, 2026-11-20"]);
        let (o, n) = parse_args(
            Verb::Timeline,
            &s(&["--since", "2026-11-01", "--since=2026-11-02"]),
        )
        .unwrap();
        assert_eq!(o.since, Some(date("2026-11-02")));
        assert_eq!(n, ["`--since` was given twice; used the last, 2026-11-02"]);
        let (o, n) = parse_args(Verb::Timeline, &s(&["--entry", "a", "--entry", "b"])).unwrap();
        assert_eq!(o.entry.as_deref(), Some("b"));
        assert_eq!(n, ["`--entry` was given twice; used the last, b"]);
        // The next word is the value only when it is not a flag: the flag that lacks its value is
        // ignored, and the next flag is read as itself and not lost as a value.
        let (o, n) = parse_args(Verb::Timeline, &s(&["--entry", "--since", "2026-11-10"])).unwrap();
        assert_eq!((o.entry, o.since), (None, Some(date("2026-11-10"))));
        assert_eq!(n, ["`--entry` had no value; ignored"]);
        let (o, _) = parse_args(Verb::Timeline, &s(&["--since", "--entry", "a"])).unwrap();
        assert_eq!((o.since, o.entry.as_deref()), (None, Some("a")));
        let (o, n) = parse_args(Verb::Decisions, &s(&["--at", "--at", "2026-11-10"])).unwrap();
        assert_eq!(o.at, Some(date("2026-11-10")));
        assert_eq!(n, ["`--at` had no value; ignored"]);
        // The `=` form takes whatever follows the sign.
        let t = parse_args(Verb::Timeline, &s(&["--entry=--x"])).unwrap().0;
        assert_eq!(t.entry.as_deref(), Some("--x"));
        // One dash is no flag of these verbs: a fragment of a key may start with it, and is taken.
        let t = parse_args(Verb::Timeline, &s(&["--entry", "-cache"]))
            .unwrap()
            .0;
        assert_eq!(t.entry.as_deref(), Some("-cache"));
    }

    // ---- hashing ----

    #[test]
    fn one_call_hashes_each_target_once() {
        let calls = Cell::new(0usize);
        let hash = memoised(|_t| {
            calls.set(calls.get() + 1);
            hash_of('1')
        });
        let a = crate::librarian::lifecycle::anchor::parse_target("src/a.rs#f").unwrap();
        let b = crate::librarian::lifecycle::anchor::parse_target("src/b.rs#g").unwrap();
        for _ in 0..3 {
            assert_eq!(hash(&a), hash_of('1'));
        }
        assert_eq!(calls.get(), 1, "the same target is hashed once");
        hash(&b);
        assert_eq!(calls.get(), 2, "another target is hashed on its own");
    }

    #[test]
    fn a_target_shared_by_decisions_is_hashed_once_for_all_of_them() {
        // Three decisions anchor the one target, and two of them rest on the first: `assess`
        // asks the hash again for each cited decision.
        let target = "src/a.rs#f";
        let docs = set(&[
            (
                path("s", "2026-11-01-a"),
                decision("A", "open", "2026-11-01", &anchored(target, '1'), ""),
            ),
            (
                path("s", "2026-11-02-b"),
                decision(
                    "B",
                    "open",
                    "2026-11-02",
                    &anchored(target, '1'),
                    "**Rests on:** [[2026-11-01-a]]",
                ),
            ),
            (
                path("s", "2026-11-03-c"),
                decision(
                    "C",
                    "open",
                    "2026-11-03",
                    &anchored(target, '1'),
                    "**Rests on:** [[2026-11-01-a]]",
                ),
            ),
        ]);
        let calls = Cell::new(0usize);
        let hash = memoised(|_t| {
            calls.set(calls.get() + 1);
            hash_of('1')
        });
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &hash);
        assert_eq!(boxes[0].in_force.len(), 3);
        assert_eq!(calls.get(), 1, "one target, one hash, for the whole call");
    }

    // ---- decisions ----

    fn fixture() -> DocSet {
        set(&[
            (
                path("s", "2026-11-01-fresh"),
                decision("Fresh one", "open", "2026-11-01", &anchored("src/a.rs#f", '1'), ""),
            ),
            (
                path("s", "2026-11-02-moved"),
                decision("Moved one", "done", "2026-11-02", &anchored("src/b.rs#g", '2'), ""),
            ),
            (
                path("s", "2026-11-03-plain"),
                decision("Plain one", "open", "2026-11-03", "", ""),
            ),
            (
                path("s", "2026-11-04-old"),
                decision(
                    "Old one",
                    "superseded",
                    "2026-11-04",
                    "closed: 2026-11-10\nlog:\n  - \"2026-11-04 open created me\"\n  - \"2026-11-10 open -> superseded me\"\n",
                    "**Superseded by:** [[2026-11-05-new]]",
                ),
            ),
            (
                path("s", "2026-11-05-new"),
                decision(
                    "New one",
                    "open",
                    "2026-11-05",
                    "",
                    "**Supersedes:** [[2026-11-04-old]]",
                ),
            ),
        ])
    }

    /// What the working tree holds: `src/a.rs#f` as anchored, `src/b.rs#g` edited.
    fn tree(t: &AnchorTarget) -> AnchorState {
        match t.to_string().as_str() {
            "src/a.rs#f" => hash_of('1'),
            "src/b.rs#g" => hash_of('9'),
            other => panic!("unexpected anchor {other}"),
        }
    }

    #[test]
    fn a_box_view_keeps_only_the_kinds_it_is_given() {
        let docs = set(&[
            (
                path("l", "2026-11-01-d"),
                decision("D", "open", "2026-11-01", "", ""),
            ),
            (
                path("l", "2026-11-02-keep"),
                law("Keep it", "in-force", "2026-11-02", "", ""),
            ),
        ]);
        let o = only("l");
        let held = |kinds: &[&str]| -> Vec<String> {
            box_views(&docs, Some(&o), kinds)
                .remove(0)
                .held
                .iter()
                .map(|h| h.doc.key.to_string())
                .collect()
        };
        assert_eq!(held(&["decision"]), ["2026-11-01-d"]);
        assert_eq!(held(&["law"]), ["2026-11-02-keep"]);
        assert_eq!(
            held(&["decision", "law"]),
            ["2026-11-02-keep", "2026-11-01-d"]
        );
    }

    #[test]
    fn a_law_is_judged_by_its_anchors_alone_and_marked_in_the_text() {
        let docs = set(&[(
            path("l", "2026-11-01-keep"),
            law(
                "Keep it",
                "in-force",
                "2026-11-01",
                &anchored("src/a.rs", '1'),
                "",
            ),
        )]);
        let o = only("l");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &["law"]), &|_| {
            hash_of('2')
        });
        assert_eq!(
            decisions_text(&boxes),
            "decisions: l (docs/boxes/l/l): 1 in force, 1 suspect, 0 hidden (superseded, dropped or promoted)\n\
             - [[2026-11-01-keep]] (law) in-force since 2026-11-01, suspect: Keep it\n\
             \x20   anchor src/a.rs changed\n\
             next, for a changed anchor: commit the file, then refresh existing anchors with codescout box <box> reaffirm <entry> --text reason - (stdin says what changed; it is kept, dated, under Reaffirmed)\n"
        );
    }

    // mutation: print the next-step line for every suspect entry, or once per entry, or never.
    #[test]
    fn the_next_step_of_a_changed_anchor_is_named_once_and_only_for_that_reason() {
        let docs = set(&[
            (
                path("l", "2026-11-01-one"),
                law(
                    "One",
                    "in-force",
                    "2026-11-01",
                    &anchored("src/a.rs", '1'),
                    "",
                ),
            ),
            (
                path("l", "2026-11-02-two"),
                law(
                    "Two",
                    "in-force",
                    "2026-11-02",
                    &anchored("src/b.rs", '1'),
                    "",
                ),
            ),
            (
                path("l", "2026-11-03-fine"),
                law(
                    "Fine",
                    "in-force",
                    "2026-11-03",
                    &anchored("src/c.rs", '1'),
                    "",
                ),
            ),
        ]);
        let o = only("l");
        let views = box_views(&docs, Some(&o), &["law"]);
        let changed = decisions_text(&reports(&docs, &views, &|_| hash_of('2')));
        assert_eq!(
            changed.matches("next, for a changed anchor").count(),
            1,
            "two suspect entries, one line: {changed}"
        );
        assert!(
            changed.ends_with("codescout box <box> reaffirm <entry> --text reason - (stdin says what changed; it is kept, dated, under Reaffirmed)\n"),
            "the line closes the text: {changed}"
        );
        let held = decisions_text(&reports(&docs, &views, &|_| hash_of('1')));
        assert!(
            !held.contains("next, for"),
            "no suspect entry, no line: {held}"
        );
    }

    // mutation: drop the `Gone` arm of the anchor reasons for a kind other than a decision.
    #[test]
    fn a_law_whose_anchor_target_is_gone_is_suspect_and_says_why() {
        let docs = set(&[(
            path("l", "2026-11-01-keep"),
            law(
                "Keep it",
                "in-force",
                "2026-11-01",
                &anchored("src/a.rs", '1'),
                "",
            ),
        )]);
        let o = only("l");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &["law"]), &|_| {
            AnchorState::Gone("file is missing".to_string())
        });
        assert_eq!(
            decisions_text(&boxes),
            "decisions: l (docs/boxes/l/l): 1 in force, 1 suspect, 0 hidden (superseded, dropped or promoted)\n\
             - [[2026-11-01-keep]] (law) in-force since 2026-11-01, suspect: Keep it\n\
             \x20   anchor src/a.rs is gone: file is missing\n"
        );
    }

    #[test]
    fn a_law_that_left_force_is_hidden_and_a_law_without_anchors_is_unanchored() {
        let docs = set(&[
            (
                path("l", "2026-11-01-old"),
                law(
                    "Old",
                    "superseded",
                    "2026-11-01",
                    &anchored("src/a.rs", '1'),
                    "",
                ),
            ),
            (
                path("l", "2026-11-02-plain"),
                law("Plain", "new", "2026-11-02", "", ""),
            ),
        ]);
        let o = only("l");
        // The superseded law is not judged and the plain one has no anchor: nothing is hashed.
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &["law"]), &|_| {
            panic!("no judged law holds an anchor")
        });
        assert_eq!(boxes[0].hidden, 1);
        assert_eq!(boxes[0].in_force.len(), 1);
        assert_eq!(boxes[0].in_force[0].state, State::Unanchored);
    }

    #[test]
    fn a_law_with_a_supersedes_line_gets_no_still_in_force_note() {
        let docs = set(&[
            (
                path("l", "2026-11-01-old"),
                decision("Old", "open", "2026-11-01", "", ""),
            ),
            (
                path("l", "2026-11-02-new"),
                law(
                    "New",
                    "new",
                    "2026-11-02",
                    "",
                    "**Supersedes:** [[2026-11-01-old]]",
                ),
            ),
        ]);
        let o = only("l");
        let boxes = reports(
            &docs,
            &box_views(&docs, Some(&o), &["decision", "law"]),
            &|_| panic!("no anchor"),
        );
        let law_line = boxes[0]
            .in_force
            .iter()
            .find(|l| l.kind == "law")
            .expect("the law is in force");
        assert!(law_line.notes.is_empty(), "{:?}", law_line.notes);
    }

    #[test]
    fn decisions_json_carries_the_kind_of_each_entry() {
        let docs = set(&[
            (
                path("l", "2026-11-01-d"),
                decision("D", "open", "2026-11-01", "", ""),
            ),
            (
                path("l", "2026-11-02-keep"),
                law("Keep it", "new", "2026-11-02", "", ""),
            ),
        ]);
        let o = only("l");
        let boxes = reports(
            &docs,
            &box_views(&docs, Some(&o), &["decision", "law"]),
            &|_| panic!("no anchor"),
        );
        let json = decisions_json(&boxes, &Gaps::default());
        let kind_of = |key: &str| {
            json["boxes"][0]["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["key"] == key)
                .unwrap()["kind"]
                .clone()
        };
        assert_eq!(kind_of("2026-11-01-d"), "decision");
        assert_eq!(kind_of("2026-11-02-keep"), "law");
    }

    #[test]
    fn decisions_text_is_a_header_a_line_per_decision_in_force_and_indented_reasons() {
        let docs = fixture();
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree);
        // Newest first. The superseded decision is hidden, the count says so.
        assert_eq!(
            decisions_text(&boxes),
            "decisions: s (docs/boxes/s/s): 4 in force, 1 suspect, 1 hidden (superseded, dropped or promoted)\n\
             - [[2026-11-05-new]] open since 2026-11-05, unanchored: New one\n\
             - [[2026-11-03-plain]] open since 2026-11-03, unanchored: Plain one\n\
             - [[2026-11-02-moved]] done since 2026-11-02, suspect: Moved one\n\
             \x20   anchor src/b.rs#g changed\n\
             - [[2026-11-01-fresh]] open since 2026-11-01, fresh: Fresh one\n\
             next, for a changed anchor: commit the file, then refresh existing anchors with codescout box <box> reaffirm <entry> --text reason - (stdin says what changed; it is kept, dated, under Reaffirmed)\n"
        );
    }

    #[test]
    fn a_superseded_decision_is_never_a_line_in_force() {
        let docs = fixture();
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree);
        let text = decisions_text(&boxes);
        assert!(!text.contains("[[2026-11-04-old]]"), "{text}");
        assert_eq!(boxes[0].hidden, 1);
    }

    #[test]
    fn a_box_with_no_decision_still_answers_with_zero_counts() {
        let docs = set(&[]);
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree);
        assert_eq!(
            decisions_text(&boxes),
            "decisions: s (docs/boxes/s/s): 0 in force, 0 suspect, 0 hidden (superseded, dropped or promoted)\n"
        );
    }

    #[test]
    fn the_root_with_no_decision_in_any_box_says_so() {
        let docs = set(&[]);
        let boxes = reports(&docs, &box_views(&docs, None, &DECISIONS), &tree);
        assert_eq!(
            decisions_text(&boxes),
            "decisions: no box holds a decision\n"
        );
    }

    #[test]
    fn the_root_lists_each_box_that_holds_a_decision_and_another_boxes_decision_stays_out_of_a_box()
    {
        let docs = set(&[
            (
                path("a", "2026-11-01-x"),
                decision("X", "open", "2026-11-01", "", ""),
            ),
            (
                path("b", "2026-11-02-y"),
                decision(
                    "Y",
                    "open",
                    "2026-11-02",
                    "",
                    "**Rests on:** [[2026-11-01-x]]",
                ),
            ),
        ]);
        let root = reports(&docs, &box_views(&docs, None, &DECISIONS), &tree);
        let text = decisions_text(&root);
        assert!(
            text.contains("decisions: a (docs/boxes/a/a): 1 in force"),
            "{text}"
        );
        assert!(
            text.contains("decisions: b (docs/boxes/b/b): 1 in force"),
            "{text}"
        );
        let o = only("b");
        let just_b = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree);
        let text = decisions_text(&just_b);
        assert!(
            text.contains("[[2026-11-02-y]]") && !text.contains("[[2026-11-01-x]]"),
            "{text}"
        );
    }

    #[test]
    fn a_supersession_whose_target_is_still_in_force_is_a_note_not_a_reason() {
        let docs = set(&[
            (
                path("s", "2026-11-01-old"),
                decision("Old", "open", "2026-11-01", "", ""),
            ),
            (
                path("s", "2026-11-02-new"),
                decision(
                    "New",
                    "open",
                    "2026-11-02",
                    "",
                    "**Supersedes:** [[2026-11-01-old]]",
                ),
            ),
        ]);
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree);
        let text = decisions_text(&boxes);
        assert!(
            text.contains(
                "- [[2026-11-02-new]] open since 2026-11-02, unanchored: New\n    supersedes [[2026-11-01-old]], which is still in force\n"
            ),
            "{text}"
        );
        assert_eq!(boxes[0].suspect(), 0);
    }
    // mutation: `supersedes_target_live` finds the old decision with `doc_of`, which refuses a key
    // that a plan shares.
    #[test]
    fn a_supersession_whose_target_is_also_a_plan_stem_is_still_a_note() {
        let docs = set(&[
            (
                path("s", "2026-11-01-old"),
                decision("Old", "open", "2026-11-01", "", ""),
            ),
            (
                "docs/plans/2026-11-01-old.md".to_string(),
                "---\ntitle: plan\n---\nthe plan\n".to_string(),
            ),
            (
                path("s", "2026-11-02-new"),
                decision(
                    "New",
                    "open",
                    "2026-11-02",
                    "",
                    "**Supersedes:** [[2026-11-01-old]]",
                ),
            ),
        ]);
        let old = Key::parse("2026-11-01-old").unwrap();
        assert!(
            docs.doc_of(&old).is_err(),
            "the setup: the old key names two files"
        );
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree);
        let text = decisions_text(&boxes);
        assert!(
            text.contains(
                "- [[2026-11-02-new]] open since 2026-11-02, unanchored: New\n    supersedes [[2026-11-01-old]], which is still in force\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn decisions_json_carries_the_facts_of_the_text_and_is_the_same_twice() {
        let docs = fixture();
        let o = only("s");
        let run = || {
            decisions_json(
                &reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree),
                &Gaps::default(),
            )
        };
        let first = run();
        assert_eq!(first.to_string(), run().to_string());
        let b = &first["boxes"][0];
        assert_eq!(b["in_force"], 4);
        assert_eq!(b["suspect"], 1);
        assert_eq!(b["hidden"], 1);
        let moved = b["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["key"] == "2026-11-02-moved")
            .unwrap();
        assert_eq!(moved["state"], "suspect");
        assert_eq!(moved["created"], "2026-11-02");
        assert_eq!(moved["status_since"], "2026-11-02");
        assert_eq!(moved["reasons"][0]["kind"], "anchor_changed");
        assert_eq!(moved["reasons"][0]["target"], "src/b.rs#g");
        assert_eq!(moved["reasons"][0]["text"], "anchor src/b.rs#g changed");
        assert_eq!(
            moved["path"], "docs/boxes/s/s/2026-11-02-moved.md",
            "a repo-relative path, never an absolute one"
        );
    }

    #[test]
    fn every_reason_has_a_kind_and_its_text() {
        let key = |k: &str| Key::parse(k).unwrap();
        let reasons = [
            Reason::AnchorChanged {
                target: "a".into(),
                uncommitted: false,
            },
            Reason::AnchorGone {
                target: "a".into(),
                why: "w".into(),
            },
            Reason::RestsOnEnded {
                key: key("k"),
                how: Ended::SupersededBy(Some(key("n"))),
            },
            Reason::RestsOnEnded {
                key: key("k"),
                how: Ended::Dropped,
            },
            Reason::RestsOnEnded {
                key: key("k"),
                how: Ended::Closed(date("2026-11-02")),
            },
            Reason::RestsOnEnded {
                key: key("k"),
                how: Ended::PromotedTo(Some(key("t"))),
            },
            Reason::RestsOnAmbiguous {
                key: key("k"),
                count: 2,
            },
            Reason::RestsOnMissing { key: key("k") },
            Reason::RestsOnUnreadable {
                key: key("k"),
                why: "w".into(),
            },
            Reason::RestsOnSuspect {
                rel: judge::SuspectEdge::RestsOn,
                key: key("k"),
                via: Vec::new(),
                cause: String::new(),
            },
        ];
        let kinds: Vec<String> = reasons
            .iter()
            .map(|r| {
                let v = reason_json(r);
                assert_eq!(v["text"], r.to_string());
                v["kind"].as_str().unwrap().to_string()
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "anchor_changed",
                "anchor_gone",
                "rests_on_ended",
                "rests_on_ended",
                "rests_on_ended",
                "rests_on_ended",
                "rests_on_ambiguous",
                "rests_on_missing",
                "rests_on_unreadable",
                "rests_on_suspect",
            ]
        );
        let how = |r: &Reason| reason_json(r)["ended"].clone();
        assert_eq!(how(&reasons[2]), json!({"how": "superseded", "by": "n"}));
        assert_eq!(how(&reasons[3]), json!({"how": "dropped"}));
        assert_eq!(
            how(&reasons[4]),
            json!({"how": "closed", "closed": "2026-11-02"})
        );
        assert_eq!(how(&reasons[5]), json!({"how": "promoted", "to": "t"}));
    }

    #[test]
    fn at_lists_what_was_in_force_on_the_date_with_no_state() {
        let docs = fixture();
        let o = only("s");
        let views = box_views(&docs, Some(&o), &DECISIONS);
        // The old decision was created 2026-11-04 and left force 2026-11-10; the new one is later.
        let on = |d: &str| at_text(&at_reports(&docs, &views, Some(&o), date(d)), date(d));
        let nov7 = on("2026-11-07");
        assert!(
            nov7.contains("[[2026-11-04-old]] created 2026-11-04: Old one"),
            "{nov7}"
        );
        assert!(nov7.contains(" on 2026-11-07: 5 in force\n"), "{nov7}");
        assert!(
            !nov7.contains(", fresh") && !nov7.contains("suspect") && !nov7.contains("unanchored"),
            "{nov7}"
        );
        let nov10 = on("2026-11-10");
        assert!(
            !nov10.contains("[[2026-11-04-old]]"),
            "left force that day: {nov10}"
        );
        let nov2 = on("2026-11-02");
        assert!(nov2.contains("2 in force"), "{nov2}");
        assert!(
            !nov2.contains("[[2026-11-03-plain]]"),
            "created later: {nov2}"
        );
        let json = at_json(
            &at_reports(&docs, &views, Some(&o), date("2026-11-02")),
            date("2026-11-02"),
            &Gaps::default(),
        );
        assert_eq!(json["at"], "2026-11-02");
        assert_eq!(json["boxes"][0]["in_force"], 2);
    }

    // ---- timeline ----

    #[test]
    fn an_entry_with_no_log_shows_one_created_line_with_its_current_status() {
        let docs = set(&[(
            path("s", "2026-11-01-plain"),
            decision("Plain", "done", "2026-11-01", "", ""),
        )]);
        let items = judge::items(&docs, None, None);
        let rows: Vec<Row> = items.iter().map(|i| Row::of(None, &docs, i)).collect();
        let span = Span::Box {
            key: "s".into(),
            dir: "docs/boxes/s/s".into(),
        };
        assert_eq!(
            timeline_text(&span, None, &rows),
            "timeline: s (docs/boxes/s/s): 1 item\n2026-11-01 [[2026-11-01-plain]] (s) created done\n"
        );
    }

    #[test]
    fn a_supersession_names_the_box_of_its_successor() {
        let docs = set(&[
            (
                path("a", "2026-11-01-old"),
                decision(
                    "Old",
                    "superseded",
                    "2026-11-01",
                    "closed: 2026-11-10\nlog:\n  - \"2026-11-01 open created me\"\n  - \"2026-11-10 open -> superseded me\"\n",
                    "**Superseded by:** [[2026-11-10-new]]",
                ),
            ),
            (
                path("b", "2026-11-10-new"),
                decision("New", "open", "2026-11-10", "", "**Supersedes:** [[2026-11-01-old]]"),
            ),
        ]);
        let rows: Vec<Row> = judge::items(&docs, None, None)
            .iter()
            .map(|i| Row::of(None, &docs, i))
            .collect();
        let text = timeline_text(&Span::Everything, None, &rows);
        assert_eq!(
            text,
            "timeline: every box: 4 items\n\
             2026-11-01 [[2026-11-01-old]] (a) created open\n\
             2026-11-10 [[2026-11-01-old]] (a) open -> superseded\n\
             2026-11-10 [[2026-11-01-old]] (a) superseded by [[2026-11-10-new]] (b)\n\
             2026-11-10 [[2026-11-10-new]] (b) created open\n"
        );
        let json = timeline_json(
            &Span::Everything,
            Some(date("2026-11-05")),
            &rows,
            &Gaps::default(),
        );
        assert_eq!(json["since"], "2026-11-05");
        assert_eq!(json["scope"], json!({"box": null}));
        assert_eq!(json["items"][2]["kind"], "superseded_by");
        assert_eq!(json["items"][2]["by_box"], "b");
        assert_eq!(json["items"][2]["by_address"], "b/b");
        assert_eq!(json["items"][1]["from"], "open");
    }

    // ---- what could not be read ----

    fn address(name: &str) -> Address {
        Address {
            box_key: Key::parse(name).unwrap(),
            collection: CollectionPath::single(Key::parse(name).unwrap()),
        }
    }

    const LEDGER: &str = "---\nkind: collection\ntitle: L\nlifetime: ledger\n\
        entry_kinds: [decision]\nstatuses: {open: open, done: terminal}\n\
        initial_status: open\n---\n";
    const GOOD: &str = "2026-11-01-good.md";
    const BAD: &str = "2026-11-02-bad.md";

    /// A git checkout with one good and one malformed decision in each of `k/adr` and `m/adr`.
    fn gapped() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let mut init = std::process::Command::new("git");
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            init.env_remove(var);
        }
        let made = init.args(["init", "-q"]).arg(d.path()).status().unwrap();
        assert!(made.success());
        for name in ["k", "m"] {
            let dir = d.path().join(format!("docs/boxes/{name}/adr"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
            std::fs::write(
                dir.join(GOOD),
                decision("Good", "open", "2026-11-01", "", ""),
            )
            .unwrap();
            std::fs::write(dir.join(BAD), "---\nkind: [entry\n---\n").unwrap();
        }
        d
    }

    /// The JSON answer of `verb` on `d`.
    fn answer(d: &tempfile::TempDir, verb: Verb, key: Option<&str>, args: &[&str]) -> Value {
        let graph = RepoGraph::new(d.path());
        let out = match verb {
            Verb::Decisions => decisions(&graph, key, &s(args), true),
            Verb::Timeline => timeline(&graph, key, &s(args), true),
        }
        .unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        serde_json::from_str(&out.stdout).unwrap()
    }

    #[test]
    fn decisions_and_timeline_name_the_entries_that_do_not_parse() {
        let d = gapped();
        let (k, m) = (
            format!("docs/boxes/k/adr/{BAD}"),
            format!("docs/boxes/m/adr/{BAD}"),
        );
        let calls: [(Verb, &[&str]); 3] = [
            (Verb::Decisions, &[]),
            (Verb::Decisions, &["--at", "2026-11-03"]),
            (Verb::Timeline, &[]),
        ];
        for (verb, args) in calls {
            let all = answer(&d, verb, None, args);
            assert_eq!(all["unparsed"], json!([k, m]), "{args:?}: {all}");
            assert_eq!(all["unread"], json!([]), "{args:?}: {all}");
            let one = answer(&d, verb, Some("k/adr"), args);
            assert_eq!(
                one["unparsed"],
                json!([k]),
                "the box alone, {args:?}: {one}"
            );
        }
        for name in ["k", "m"] {
            std::fs::remove_file(d.path().join(format!("docs/boxes/{name}/adr/{BAD}"))).unwrap();
        }
        let clean = answer(&d, Verb::Decisions, None, &[]);
        assert_eq!(clean["unparsed"], json!([]), "{clean}");
    }

    /// The load of one box follows its citations into others; a file there is no gap of this box.
    #[test]
    fn one_box_does_not_name_a_cited_file_of_another_box() {
        let d = gapped();
        let bad = d.path().join("docs/boxes/m/adr/2026-11-03-cited.md");
        std::fs::write(bad, "---\nkind: [entry\n---\n").unwrap();
        let citing = decision(
            "Good",
            "open",
            "2026-11-01",
            "",
            "**Rests on:** [[2026-11-03-cited]]",
        );
        std::fs::write(d.path().join(format!("docs/boxes/k/adr/{GOOD}")), citing).unwrap();
        let v = answer(&d, Verb::Decisions, Some("k/adr"), &[]);
        assert_eq!(
            v["unparsed"],
            json!([format!("docs/boxes/k/adr/{BAD}")]),
            "{v}"
        );
    }

    /// The chain of an entry may run through any box, so its answer names the gaps of all of them.
    #[test]
    fn a_chain_names_the_gaps_of_every_box() {
        let d = gapped();
        let other = d.path().join("docs/boxes/m/adr");
        std::fs::rename(other.join(GOOD), other.join("2026-11-01-other.md")).unwrap();
        let v = answer(
            &d,
            Verb::Timeline,
            Some("k/adr"),
            &["--entry", "2026-11-01-good"],
        );
        assert_eq!(v["unparsed"].as_array().unwrap().len(), 2, "{v}");
    }

    #[cfg(unix)]
    #[test]
    fn decisions_and_timeline_name_an_entry_that_is_a_symlink_to_nothing() {
        let d = gapped();
        let bad = d.path().join(format!("docs/boxes/k/adr/{BAD}"));
        std::fs::remove_file(&bad).unwrap();
        std::os::unix::fs::symlink("nowhere.md", &bad).unwrap();
        for verb in [Verb::Decisions, Verb::Timeline] {
            let v = answer(&d, verb, Some("k/adr"), &[]);
            assert_eq!(v["unparsed"], json!([]), "{v}");
            assert_eq!(v["unread"].as_array().unwrap().len(), 1, "{v}");
            assert_eq!(v["unread"][0]["path"], format!("docs/boxes/k/adr/{BAD}"));
            assert!(
                v["unread"][0]["reason"]
                    .as_str()
                    .unwrap()
                    .contains("symlink"),
                "{v}"
            );
        }
    }

    /// A decision deleted and not committed yet is gone, not unread, and so is a readme no reader of
    /// decisions needs.
    #[cfg(unix)]
    #[test]
    fn a_deleted_entry_and_a_dangling_readme_are_no_gap() {
        let d = gapped();
        let git = |args: &[&str]| {
            let mut cmd = std::process::Command::new("git");
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            assert!(cmd
                .arg("-C")
                .arg(d.path())
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        git(&["add", "--", "docs"]);
        for name in ["k", "m"] {
            std::fs::remove_file(d.path().join(format!("docs/boxes/{name}/adr/{BAD}"))).unwrap();
        }
        let readme = d.path().join("docs/boxes/m/adr/readme.md");
        std::fs::remove_file(&readme).unwrap();
        std::os::unix::fs::symlink("nowhere", &readme).unwrap();
        let v = answer(&d, Verb::Decisions, None, &[]);
        assert_eq!(
            (&v["unparsed"], &v["unread"]),
            (&json!([]), &json!([])),
            "{v}"
        );
    }

    /// Git lists nothing below a link, so only the walk of the folders can name it. A folder with
    /// no readme is read, and is no gap.
    #[cfg(unix)]
    #[test]
    fn the_answers_over_every_box_name_a_folder_no_reader_enters() {
        let d = gapped();
        std::os::unix::fs::symlink("nowhere", d.path().join("docs/boxes/k/issues")).unwrap();
        let named = d.path().join("docs/boxes/k/Old");
        std::fs::create_dir(&named).unwrap();
        std::fs::write(named.join("readme.md"), LEDGER).unwrap();
        std::fs::remove_file(d.path().join("docs/boxes/m/adr/readme.md")).unwrap();
        for verb in [Verb::Decisions, Verb::Timeline] {
            let v = answer(&d, verb, None, &[]);
            let paths: Vec<&str> = v["unread"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u["path"].as_str().unwrap())
                .collect();
            assert_eq!(paths, ["docs/boxes/k/Old", "docs/boxes/k/issues"], "{v}");
        }
        let one = answer(&d, Verb::Decisions, Some("k/adr"), &[]);
        assert_eq!(one["unread"], json!([]), "{one}");
    }

    #[cfg(unix)]
    #[test]
    fn a_boxes_folder_that_cannot_be_read_is_refused_by_both_verbs() {
        let d = gapped();
        std::fs::remove_dir_all(d.path().join("docs/boxes")).unwrap();
        std::os::unix::fs::symlink("nowhere", d.path().join("docs/boxes")).unwrap();
        let graph = RepoGraph::new(d.path());
        for out in [
            decisions(&graph, None, &[], true).unwrap(),
            timeline(&graph, None, &[], true).unwrap(),
        ] {
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.contains("docs/boxes is a symlink"), "{out:?}");
        }
    }

    #[test]
    fn a_timeline_item_carries_the_address_that_tells_two_collections_of_one_name_apart() {
        let d = gapped();
        let v = answer(&d, Verb::Timeline, None, &[]);
        let mut places: Vec<(&str, &str)> = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| (i["box"].as_str().unwrap(), i["address"].as_str().unwrap()))
            .collect();
        places.sort_unstable();
        assert_eq!(places, [("adr", "k/adr"), ("adr", "m/adr")], "{v}");
    }

    // ---- the read contract ----

    fn keys_of(v: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        keys
    }

    /// External JSON consumers parse these three outputs. A new key: add it to
    /// the set here. A removed or renamed key, or a changed type or meaning: also raise
    /// `READ_SCHEMA_VERSION` and update downstream contract tests.
    const ON_CHANGE: &str = "a read-contract key set changed: see READ_SCHEMA_VERSION";

    #[test]
    fn the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys() {
        let docs = fixture();
        let o = only("s");
        let now = decisions_json(
            &reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &tree),
            &Gaps::default(),
        );
        assert_eq!(now["schema_version"], 2, "{now}");
        assert_eq!(
            keys_of(&now),
            [
                "at",
                "boxes",
                "schema_version",
                "shown",
                "unparsed",
                "unread",
                "verb"
            ],
            "{ON_CHANGE}"
        );
        let b = &now["boxes"][0];
        assert_eq!(
            keys_of(b),
            [
                "conflicts",
                "decisions",
                "dir",
                "hidden",
                "in_force",
                "key",
                "proposed",
                "scope",
                "suspect"
            ],
            "{ON_CHANGE}"
        );
        let lines = b["decisions"].as_array().unwrap();
        assert!(!lines.is_empty(), "the fixture must hold a decision: {now}");
        for line in lines {
            assert_eq!(
                keys_of(line),
                [
                    "conflicts",
                    "created",
                    "key",
                    "kind",
                    "notes",
                    "path",
                    "reasons",
                    "rests_on",
                    "scope",
                    "state",
                    "status",
                    "status_since",
                    "summary",
                    "supersedes",
                    "title"
                ],
                "{ON_CHANGE}"
            );
        }

        let at = at_json(
            &[AtBox {
                key: "s".into(),
                dir: "docs/boxes/s/s".into(),
                in_force: vec![AtLine {
                    key: "2026-11-01-a".into(),
                    title: "A".into(),
                    created: date("2026-11-01"),
                    path: "docs/boxes/s/s/2026-11-01-a.md".into(),
                }],
            }],
            date("2026-11-02"),
            &Gaps::default(),
        );
        assert_eq!(at["schema_version"], 2, "{at}");
        assert_eq!(
            keys_of(&at),
            [
                "at",
                "boxes",
                "schema_version",
                "shown",
                "unparsed",
                "unread",
                "verb"
            ],
            "{ON_CHANGE}"
        );
        assert_eq!(
            keys_of(&at["boxes"][0]),
            ["decisions", "dir", "in_force", "key"],
            "{ON_CHANGE}"
        );
        assert_eq!(
            keys_of(&at["boxes"][0]["decisions"][0]),
            ["created", "key", "path", "title"],
            "{ON_CHANGE}"
        );

        let row = |what: What| Row {
            date: date("2026-11-01"),
            key: "2026-11-01-a".into(),
            address: address("s"),
            title: Some("Decision A".into()),
            summary: Some("First sentence.".into()),
            what,
        };
        let rows = [
            row(What::Created {
                status: "open".into(),
            }),
            row(What::Changed {
                from: "open".into(),
                to: "done".into(),
            }),
            row(What::Confirmed {
                status: "open".into(),
            }),
            row(What::Edited {
                field: "title".into(),
            }),
            row(What::SupersededBy {
                by: "2026-11-02-b".into(),
                by_address: Some(address("s")),
            }),
        ];
        let spans = [
            (
                Span::Box {
                    key: "s".into(),
                    dir: "docs/boxes/s/s".into(),
                },
                vec!["box", "dir"],
            ),
            (Span::Everything, vec!["box"]),
            (
                Span::Chain(vec![Key::parse("2026-11-01-a").unwrap()]),
                vec!["chain"],
            ),
        ];
        for (span, scope_keys) in &spans {
            let t = timeline_json(span, None, &rows, &Gaps::default());
            assert_eq!(t["schema_version"], 2, "{t}");
            assert_eq!(
                keys_of(&t),
                [
                    "items",
                    "schema_version",
                    "scope",
                    "shown",
                    "since",
                    "unparsed",
                    "unread",
                    "verb"
                ],
                "{ON_CHANGE}"
            );
            assert_eq!(keys_of(&t["scope"]), *scope_keys, "{ON_CHANGE}");
        }
        let t = timeline_json(&Span::Everything, None, &rows, &Gaps::default());
        let per_kind: [&[&str]; 5] = [
            &[
                "address", "box", "date", "key", "kind", "status", "summary", "title",
            ],
            &[
                "address", "box", "date", "from", "key", "kind", "summary", "title", "to",
            ],
            &[
                "address", "box", "date", "key", "kind", "status", "summary", "title",
            ],
            &[
                "address", "box", "date", "field", "key", "kind", "summary", "title",
            ],
            &[
                "address",
                "box",
                "by",
                "by_address",
                "by_box",
                "date",
                "key",
                "kind",
                "summary",
                "title",
            ],
        ];
        let items = t["items"].as_array().unwrap();
        assert_eq!(items.len(), per_kind.len(), "one item per kind: {t}");
        for (item, expected) in items.iter().zip(per_kind) {
            assert_eq!(keys_of(item), expected, "{ON_CHANGE}: {item}");
        }
    }

    #[test]
    fn decisions_json_carries_rests_on_for_judged_entries_and_supersedes_for_decisions() {
        let docs = set(&[
            (
                path("s", "2026-11-01-base"),
                decision("Base", "open", "2026-11-01", "", ""),
            ),
            (
                path("s", "2026-11-01-old"),
                decision(
                    "Old",
                    "superseded",
                    "2026-11-01",
                    "closed: 2026-11-05\n",
                    "",
                ),
            ),
            (
                path("s", "2026-11-05-cur"),
                decision(
                    "Cur",
                    "open",
                    "2026-11-05",
                    "",
                    "**Rests on:** [[2026-11-01-base]]\n\n\
                     **Supersedes:** [[2026-11-01-old]]\n\n\
                     **Context:** [[2026-11-01-noise]]",
                ),
            ),
            (
                path("s", "2026-11-06-law"),
                law(
                    "Law",
                    "new",
                    "2026-11-06",
                    "",
                    "**Rests on:** [[2026-11-01-base]]\n\n**Supersedes:** [[2026-11-01-old]]",
                ),
            ),
        ]);
        let o = only("s");
        let out = decisions_json(
            &reports(
                &docs,
                &box_views(&docs, Some(&o), &["decision", "law"]),
                &|_| panic!("no anchor"),
            ),
            &Gaps::default(),
        );
        let lines = out["boxes"][0]["decisions"].as_array().unwrap();
        let by_key = |k: &str| {
            lines
                .iter()
                .find(|l| l["key"] == k)
                .unwrap_or_else(|| panic!("missing {k} in {out}"))
        };
        assert_eq!(
            by_key("2026-11-05-cur")["rests_on"],
            json!(["2026-11-01-base"])
        );
        assert_eq!(
            by_key("2026-11-05-cur")["supersedes"],
            json!(["2026-11-01-old"])
        );
        assert_eq!(by_key("2026-11-01-base")["rests_on"], json!([]));
        assert_eq!(by_key("2026-11-01-base")["supersedes"], json!([]));
        assert_eq!(
            by_key("2026-11-06-law")["rests_on"],
            json!(["2026-11-01-base"])
        );
        assert_eq!(by_key("2026-11-06-law")["supersedes"], json!([]));
    }

    #[test]
    fn proposed_decisions_separate_from_in_force_and_active_conflicts_mark_both_sides() {
        let docs = set(&[
            (
                path("s", "2026-11-01-rule"),
                decision("Rule A", "accepted", "2026-11-01", "", ""),
            ),
            (
                path("s", "2026-11-02-prop"),
                decision(
                    "Proposal against Rule A",
                    "proposed",
                    "2026-11-02",
                    "",
                    "**Conflicts with:** [[2026-11-01-rule]]",
                ),
            ),
            (
                path("s", "2026-11-03-clash-1"),
                decision("Active clash 1", "accepted", "2026-11-03", "", ""),
            ),
            (
                path("s", "2026-11-04-clash-2"),
                decision(
                    "Active clash 2",
                    "accepted",
                    "2026-11-04",
                    "",
                    "**Conflicts with:** [[2026-11-03-clash-1]]",
                ),
            ),
        ]);
        let o = only("s");
        let boxes = reports(&docs, &box_views(&docs, Some(&o), &DECISIONS), &|_| {
            panic!("no anchor")
        });
        assert_eq!(boxes[0].in_force.len(), 3);
        assert_eq!(boxes[0].proposed.len(), 1);
        assert_eq!(boxes[0].conflicts(), 2);
        let text = decisions_text(&boxes);
        assert!(
            text.contains("3 in force, 1 proposed, 0 suspect, 2 conflicts, 0 hidden"),
            "{text}"
        );
        assert!(
            text.contains("- [[2026-11-03-clash-1]] accepted since 2026-11-03, CONFLICT: Active clash 1\n    conflicts with [[2026-11-04-clash-2]] (both in force)\n"),
            "{text}"
        );
        assert!(
            text.contains("- [[2026-11-02-prop]] proposed since 2026-11-02: Proposal against Rule A\n    conflicts with [[2026-11-01-rule]]\n"),
            "{text}"
        );
        let out = decisions_json(&boxes, &Gaps::default());
        let b = &out["boxes"][0];
        assert_eq!(b["in_force"], 3);
        assert_eq!(b["conflicts"], 2);
        assert_eq!(b["proposed"].as_array().unwrap().len(), 1);
        assert_eq!(b["proposed"][0]["key"], "2026-11-02-prop");
        assert_eq!(b["proposed"][0]["state"], "proposed");
        assert_eq!(b["proposed"][0]["conflicts"], json!(["2026-11-01-rule"]));
    }

    // mutation: `Row::of` finds the successor with `doc_of`, which refuses a key that a plan shares.
    #[test]
    fn a_supersession_keeps_the_box_of_a_successor_whose_key_is_also_a_plan_stem() {
        let all = [
            (
                path("a", "2026-11-01-old"),
                decision(
                    "Old",
                    "superseded",
                    "2026-11-01",
                    "closed: 2026-11-10\n",
                    "**Superseded by:** [[2026-11-10-new]]",
                ),
            ),
            (
                path("b", "2026-11-10-new"),
                decision(
                    "New",
                    "open",
                    "2026-11-10",
                    "",
                    "**Supersedes:** [[2026-11-01-old]]",
                ),
            ),
            (
                "docs/plans/2026-11-10-new.md".to_string(),
                "---\ntitle: plan\n---\nthe plan\n".to_string(),
            ),
        ];
        let loaded = set(&all);
        // In a real `timeline --entry` the plan is in the index and never loaded.
        let mut unloaded = loaded.clone();
        unloaded.docs.retain(|p, _| !p.starts_with("docs/plans/"));
        for (docs, how) in [(loaded, "loaded"), (unloaded, "indexed only")] {
            let new = Key::parse("2026-11-10-new").unwrap();
            assert!(
                docs.doc_of(&new).is_err(),
                "the setup ({how}): the successor's key names two files"
            );
            let rows: Vec<Row> = judge::items(&docs, None, None)
                .iter()
                .map(|i| Row::of(None, &docs, i))
                .collect();
            let text = timeline_text(&Span::Everything, None, &rows);
            assert!(
                text.contains("superseded by [[2026-11-10-new]] (b)\n"),
                "{how}: {text}"
            );
            let json = timeline_json(&Span::Everything, None, &rows, &Gaps::default());
            let by: Vec<&Value> = json["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| i["kind"] == "superseded_by")
                .collect();
            assert_eq!(by.len(), 1, "{how}: {json}");
            assert_eq!(by[0]["by_box"], "b", "{how}");
        }
    }

    #[test]
    fn an_entry_fragment_must_name_one_decision() {
        let docs = set(&[
            (
                path("s", "2026-11-01-alpha"),
                decision("Alpha", "open", "2026-11-01", "", ""),
            ),
            (
                path("s", "2026-11-02-alpine"),
                decision("Alpine", "open", "2026-11-02", "", ""),
            ),
        ]);
        let views = box_views(&docs, None, &DECISIONS);
        let key = |w: &str| resolve_entry(&views, w, "every box");
        assert_eq!(
            key("2026-11-01-alpha").unwrap().as_str(),
            "2026-11-01-alpha"
        );
        assert_eq!(
            key("[[2026-11-01-Alpha]]").unwrap().as_str(),
            "2026-11-01-alpha"
        );
        assert_eq!(key("alph").unwrap().as_str(), "2026-11-01-alpha");
        let tie = key("2026-11-0").unwrap_err();
        assert!(
            tie.contains("fits 2 decisions") && tie.contains("Alpine"),
            "{tie}"
        );
        let none = key("zzz").unwrap_err();
        assert!(
            none.contains("no decision matches \"zzz\"") && none.contains("2 decisions"),
            "{none}"
        );
    }
    #[test]
    fn two_decisions_of_one_key_are_told_apart_by_their_file_and_box() {
        let docs = set(&[
            (
                path("a", "2026-11-01-twin"),
                decision("Twin of a", "open", "2026-11-01", "", ""),
            ),
            (
                path("b", "2026-11-01-twin"),
                decision("Twin of b", "open", "2026-11-03", "", ""),
            ),
            (
                path("b", "2026-11-02-other"),
                decision("Other", "open", "2026-11-02", "", ""),
            ),
        ]);
        let views = box_views(&docs, None, &DECISIONS);
        let tie = resolve_entry(&views, "2026-11-01-twin", "every box").unwrap_err();
        for named in [
            "docs/boxes/a/a/2026-11-01-twin.md (box a)  Twin of a",
            "docs/boxes/b/b/2026-11-01-twin.md (box b)  Twin of b",
            "rename one of them",
        ] {
            assert!(tie.contains(named), "{named}: {tie}");
        }
        // A tie between different keys is still told apart by the keys.
        let more = set(&[
            (
                path("a", "2026-12-01-p"),
                decision("P", "open", "2026-12-01", "", ""),
            ),
            (
                path("b", "2026-12-02-q"),
                decision("Q", "open", "2026-12-02", "", ""),
            ),
        ]);
        let tie = resolve_entry(
            &box_views(&more, None, &DECISIONS),
            "2026-12-0",
            "every box",
        )
        .unwrap_err();
        assert!(
            tie.contains("2026-12-02-q  Q") && tie.contains("name one by more of its key"),
            "{tie}"
        );
    }

    // mutation: the shared-key refusal looks at the decisions the box holds, so a `--box` scope
    // hides the twin of another box.
    #[test]
    fn a_key_that_two_decisions_of_the_set_share_is_refused_with_each_file_and_box() {
        let docs = set(&[
            (
                path("a", "2026-11-01-twin"),
                decision("Twin of a", "open", "2026-11-01", "", ""),
            ),
            (
                path("b", "2026-11-01-twin"),
                decision("Twin of b", "open", "2026-11-03", "", ""),
            ),
            (
                "docs/plans/2026-11-02-solo.md".to_string(),
                "---\ntitle: plan\n---\nthe plan\n".to_string(),
            ),
            (
                path("a", "2026-11-02-solo"),
                decision("Solo", "open", "2026-11-02", "", ""),
            ),
        ]);
        let twin = Key::parse("2026-11-01-twin").unwrap();
        assert_eq!(
            decision_paths_named(&docs, &twin),
            vec![
                (path("a", "2026-11-01-twin"), "a".to_string()),
                (path("b", "2026-11-01-twin"), "b".to_string()),
            ]
        );
        let why = refuse_a_shared_key(&docs, &twin).unwrap_err();
        assert!(
            why.contains("names 2 decisions")
                && why.contains("docs/boxes/a/a/2026-11-01-twin.md (box a)")
                && why.contains("docs/boxes/b/b/2026-11-01-twin.md (box b)"),
            "{why}"
        );
        // A plan that shares the stem of one decision is no second decision.
        let solo = Key::parse("2026-11-02-solo").unwrap();
        assert_eq!(decision_paths_named(&docs, &solo).len(), 1);
        assert_eq!(refuse_a_shared_key(&docs, &solo), Ok(()));
        let ghost = Key::parse("2026-11-09-ghost").unwrap();
        assert!(decision_paths_named(&docs, &ghost).is_empty());
        assert_eq!(refuse_a_shared_key(&docs, &ghost), Ok(()));
    }
}
