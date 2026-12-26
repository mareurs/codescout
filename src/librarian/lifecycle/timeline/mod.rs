//! The box timeline: decisions are lifecycle entries in box folders, and a decision's standing
//! depends on documents in other boxes. `load` is the I/O layer that finds and parses exactly the
//! documents a box's decisions need; the judgements over that document set sit here and are pure:
//! no file, no git, no clock. The only way [`assess`] learns the state of an anchor is the `hash`
//! closure its caller passes.
//!
//! Dates are days, not instants: every comparison is on `NaiveDate`, and "after" means strictly
//! later, as `checks::cited_target_closed` compares.

mod anchor_cache;
pub mod load;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use chrono::NaiveDate;

use crate::librarian::identity::key::Key;
use crate::librarian::kg::ontology::{classify_relation_label, RelationDirection};
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::anchor::{Anchor, AnchorTarget};
use crate::librarian::lifecycle::checks::local_target;
use crate::librarian::lifecycle::entry::EntryMeta;
use crate::librarian::lifecycle::layout::{Placement, Role};
use crate::librarian::lifecycle::log::LogEvent;
use load::{AnchorState, Doc, DocSet, Resolution, SUPERSEDED_BY};

/// The status of a proposed decision awaiting ruling (not yet in force).
pub const PROPOSED: &str = "proposed";
/// The status of a decision a successor replaced.
const SUPERSEDED: &str = "superseded";
/// The status of a decision withdrawn without a successor.
const DROPPED: &str = "dropped";
/// The status of a decision whose content moved to a box that lasts (a sprint box ends its
/// decisions so); the decision lives on in the target its `**Promoted to:**` line names.
const PROMOTED: &str = "promoted";
/// The label of the line that names where a promoted entry went.
const PROMOTED_TO: &str = "Promoted to";
/// The label of the line that names what this decision replaces (a backward label).
const SUPERSEDES: &str = "Supersedes";
/// The `entry_kind` of a decision.
const DECISION: &str = load::DECISION_KIND;
/// Why a cited file reads as unreadable when the loader never tried it.
const NOT_LOADED: &str = "not loaded";

/// Whether `meta` is in `"proposed"` status (pending ruling, not yet in force).
pub fn is_proposed(meta: &EntryMeta) -> bool {
    meta.status == PROPOSED
}

/// Whether `meta` has left force (`superseded`, `dropped`, or `promoted`).
pub fn has_left_force(meta: &EntryMeta) -> bool {
    is_ending(&meta.status)
}

/// Whether `status` is a status in force: neither terminal-ending (`superseded`, `dropped`,
/// `promoted`) nor `proposed`.
pub fn is_in_force_status(status: &str) -> bool {
    !is_ending(status) && status != PROPOSED
}

/// Whether the entry is in force: any status except `proposed`, `superseded`, `dropped` and
/// `promoted`. A `done` or `adopted` decision is in force, and so is an archived one.
pub fn in_force(meta: &EntryMeta) -> bool {
    is_in_force_status(&meta.status)
}

fn is_ending(status: &str) -> bool {
    status == SUPERSEDED || status == DROPPED || status == PROMOTED
}

/// The date the decision left force: the date of the first `log` item whose new status is
/// `superseded`, `dropped` or `promoted`; for an entry with no such item, its `closed` date when its
/// status is one of them. The `closed` date of a `done` decision is not such a date.
pub fn left_force_on(meta: &EntryMeta) -> Option<NaiveDate> {
    let logged = meta.log.iter().find(|item| match &item.event {
        LogEvent::Created { status } => is_ending(status),
        LogEvent::Changed { to, .. } => is_ending(to),
        // A confirmation does not move the status; it can only follow an earlier ending. An edit
        // does not move it either.
        LogEvent::Confirmed { .. } | LogEvent::Edited { .. } => false,
    });
    match logged {
        Some(item) => Some(item.date),
        None if is_ending(&meta.status) => meta.closed,
        None => None,
    }
}

/// The date a decision that left force (`superseded`, `dropped` or `promoted`) ended. A `proposed`
/// decision has not ended (it never entered force), so it returns `None`.
fn ended_on(meta: &EntryMeta) -> Option<NaiveDate> {
    is_ending(&meta.status).then(|| left_force_on(meta).unwrap_or(meta.status_since))
}

/// The date a decision first entered force. An entry created in `proposed` status enters force on
/// the first log event that moves it into an in-force status (or `None` if still `proposed` or
/// dropped without ever entering force).
pub fn entered_force_on(meta: &EntryMeta) -> Option<NaiveDate> {
    let initial = meta
        .log
        .iter()
        .find_map(|l| match &l.event {
            LogEvent::Created { status } | LogEvent::Confirmed { status } => Some(status.as_str()),
            LogEvent::Changed { from, .. } => Some(from.as_str()),
            LogEvent::Edited { .. } => None,
        })
        .unwrap_or(meta.status.as_str());
    if initial != PROPOSED {
        return Some(meta.created);
    }
    let accepted = meta.log.iter().find_map(|l| match &l.event {
        LogEvent::Changed { to, .. } | LogEvent::Created { status: to }
            if is_in_force_status(to) =>
        {
            Some(l.date)
        }
        _ => None,
    });
    accepted.or_else(|| in_force(meta).then_some(meta.status_since))
}

/// How a document a decision rests on ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// A decision that a successor replaced; `None` when no `**Superseded by:**` line names one.
    SupersededBy(Option<Key>),
    /// A decision withdrawn without a successor.
    Dropped,
    /// A decision whose content moved to a box that lasts; `None` when its `**Promoted to:**` line
    /// names a file or nothing, not an entry.
    PromotedTo(Option<Key>),
    /// Any other document, closed on this date.
    Closed(NaiveDate),
}

/// Which canonical relation propagates transitive `SUSPECT` from upstream target to downstream doc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspectEdge {
    RestsOn,
    Implements,
}

impl SuspectEdge {
    pub fn as_str(self) -> &'static str {
        match self {
            SuspectEdge::RestsOn => "rests_on",
            SuspectEdge::Implements => "implements",
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            SuspectEdge::RestsOn => "rests on",
            SuspectEdge::Implements => "implements",
        }
    }
}

/// One reason a document or judged entry is suspect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The anchor's target text hashes to another value. `uncommitted`: the file also differs
    /// from `HEAD`, so the change may be work in progress that a commit has not yet published.
    AnchorChanged { target: String, uncommitted: bool },
    /// The anchor's target cannot be hashed: the file is missing, or no symbol or heading matches.
    AnchorGone { target: String, why: String },
    /// A forward citation names a document that ended after this decision's `status_since`.
    RestsOnEnded { key: Key, how: Ended },
    /// A citation's key names two or more documents: the reader cannot tell which one it means.
    RestsOnAmbiguous { key: Key, count: usize },
    /// A citation's key names no document: a deleted or renamed document is a change under it.
    RestsOnMissing { key: Key },
    /// A citation's key names one document that the reader could not read.
    RestsOnUnreadable { key: Key, why: String },
    /// An upstream document along `rests_on` or `implements` is suspect (1 or more hops).
    RestsOnSuspect {
        rel: SuspectEdge,
        key: Key,
        /// Additional intermediate/terminal hops after `key` along the shortest provenance chain.
        via: Vec<Key>,
        /// Root-cause direct reason on the terminal upstream document.
        cause: String,
    },
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::AnchorChanged {
                target,
                uncommitted: false,
            } => write!(f, "anchor {target} changed"),
            Reason::AnchorChanged {
                target,
                uncommitted: true,
            } => write!(
                f,
                "anchor {target} changed (the file has uncommitted edits)"
            ),
            Reason::AnchorGone { target, why } => write!(f, "anchor {target} is gone: {why}"),
            Reason::RestsOnEnded { key, how } => {
                write!(f, "rests on [[{key}]], which ")?;
                match how {
                    Ended::SupersededBy(Some(new)) => write!(f, "was superseded by [[{new}]]"),
                    Ended::SupersededBy(None) => write!(f, "was superseded"),
                    Ended::Dropped => write!(f, "was dropped"),
                    Ended::PromotedTo(Some(to)) => write!(f, "was promoted to [[{to}]]"),
                    Ended::PromotedTo(None) => write!(f, "was promoted"),
                    Ended::Closed(date) => write!(f, "closed {}", date.format("%Y-%m-%d")),
                }
            }
            Reason::RestsOnAmbiguous { key, count } => {
                write!(f, "rests on [[{key}]], which names {count} documents")
            }
            Reason::RestsOnMissing { key } => {
                write!(f, "rests on [[{key}]], which names no document")
            }
            Reason::RestsOnUnreadable { key, why } => {
                write!(f, "rests on [[{key}]], which cannot be read: {why}")
            }
            Reason::RestsOnSuspect {
                rel,
                key,
                via,
                cause,
            } => {
                let verb = rel.verb();
                if via.is_empty() {
                    if cause.is_empty() {
                        write!(f, "{verb} [[{key}]], which is suspect")
                    } else {
                        write!(f, "{verb} [[{key}]], which is suspect ({cause})")
                    }
                } else {
                    write!(f, "{verb} [[{key}]]")?;
                    for hop in via {
                        write!(f, " -> [[{hop}]]")?;
                    }
                    if cause.is_empty() {
                        write!(f, ": suspect")
                    } else {
                        write!(f, ": {cause}")
                    }
                }
            }
        }
    }
}

/// A decision in force, judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// It has anchors and no reason holds.
    Fresh,
    /// It has no anchors and no reason holds: nothing in it can go stale on its own.
    Unanchored,
    /// At least one reason holds. Never empty.
    Suspect(Vec<Reason>),
}

/// Outgoing foundation edges (`rests_on` and `implements`, including normalized aliases `assumes`
/// and inverse `Supports` / `Implemented by` written on other documents in `set`) from `doc`, each
/// `(SuspectEdge, Key)` once in deterministic order, excluding self-citations.
fn foundation_edges(set: &DocSet, doc: &Doc) -> Vec<(SuspectEdge, Key)> {
    let empty = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for r in &doc.relations {
        let Some(target) = local_target(r).filter(|k| **k != doc.key) else {
            continue;
        };
        let Some(resolved) = classify_relation_label(&r.label, &empty) else {
            continue;
        };
        if resolved.direction != RelationDirection::Forward {
            continue;
        }
        let edge = match resolved.canonical_rel.as_str() {
            "rests_on" => SuspectEdge::RestsOn,
            "implements" => SuspectEdge::Implements,
            _ => continue,
        };
        if seen.insert((edge.as_str(), target.clone())) {
            out.push((edge, target.clone()));
        }
    }
    // Inverse edges written on other documents (`other` wrote `**Supports:** [[doc.key]]` ->
    // `doc --rests_on--> other`, or `**Implemented by:** [[doc.key]]` -> `doc --implements--> other`).
    let mut inverse_hits: Vec<(Key, SuspectEdge)> = Vec::new();
    for other in set.docs.values() {
        if other.key == doc.key {
            continue;
        }
        for r in &other.relations {
            if local_target(r) != Some(&doc.key) {
                continue;
            }
            let Some(resolved) = classify_relation_label(&r.label, &empty) else {
                continue;
            };
            if resolved.direction != RelationDirection::Inverse {
                continue;
            }
            let edge = match resolved.canonical_rel.as_str() {
                "rests_on" => SuspectEdge::RestsOn,
                "implements" => SuspectEdge::Implements,
                _ => continue,
            };
            inverse_hits.push((other.key.clone(), edge));
        }
    }
    inverse_hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.as_str().cmp(b.1.as_str())));
    for (target, edge) in inverse_hits {
        if seen.insert((edge.as_str(), target.clone())) {
            out.push((edge, target));
        }
    }
    out
}

/// The keys the lines labelled `label` (ignoring ASCII case) cite, naming this repository, in the
/// order written.
fn labelled_targets<'d>(doc: &'d Doc, label: &'d str) -> impl Iterator<Item = &'d Key> {
    doc.relations
        .iter()
        .filter(move |r| r.label.eq_ignore_ascii_case(label))
        .filter_map(local_target)
}

/// Whether a non-ending lifecycle `status` represents a built/fulfilled foundation (same
/// satisfying set as Work DAG `depends_on`, minus `promoted` which `is_ending` handles first).
fn is_satisfying_foundation_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    !is_ending(&lower)
        && crate::librarian::kg::datalog::SATISFYING_STATUSES.contains(&lower.as_str())
}

/// How and on which day `cited` ended after `since` (or ended at all when `since` is `None`), when
/// it did.
fn ended_after(cited: &Doc, since: Option<NaiveDate>) -> Option<(Ended, NaiveDate)> {
    let after_since = |end_date: NaiveDate| since.is_none_or(|s| end_date > s);
    if let Some(meta) = cited.meta.as_ref() {
        if is_ending(&meta.status) {
            let end_date = ended_on(meta)?;
            if !after_since(end_date) {
                return None;
            }
            let how = match meta.status.as_str() {
                DROPPED => Ended::Dropped,
                PROMOTED => Ended::PromotedTo(labelled_targets(cited, PROMOTED_TO).next().cloned()),
                _ => Ended::SupersededBy(successor(cited)),
            };
            return Some((how, end_date));
        }
        if DocSet::is_decision(cited) || is_satisfying_foundation_status(&meta.status) {
            return None;
        }
    }
    cited
        .closed
        .filter(|closed| after_since(*closed))
        .map(|closed| (Ended::Closed(closed), closed))
}

/// Whether `doc` is live enough to transmit transitive `SUSPECT` along `rests_on` / `implements`.
fn doc_transmits_drift(doc: &Doc) -> bool {
    match &doc.meta {
        Some(meta) => !is_ending(&meta.status),
        None => doc.doc_live && doc.closed.is_none(),
    }
}

/// The anchor reasons of an entry: each anchor whose target now hashes to another value
/// ([`Reason::AnchorChanged`]) or cannot be hashed ([`Reason::AnchorGone`]), in the order the
/// anchors are written. A fresh anchor gives none. `hash` gives the state of each target in the
/// working tree.
pub fn anchor_reasons(
    meta: &EntryMeta,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<Reason> {
    anchor_list_reasons(&meta.anchors, hash)
}

/// [`anchor_reasons`] over a plain anchor list, for a document that is no entry (a spec or a plan).
pub fn anchor_list_reasons(
    anchors: &[Anchor],
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<Reason> {
    let mut reasons = Vec::new();
    for anchor in anchors {
        match hash(&anchor.target) {
            AnchorState::Hash(now) | AnchorState::Edited(now) if now == anchor.hash => {}
            AnchorState::Hash(_) => reasons.push(Reason::AnchorChanged {
                target: anchor.target.to_string(),
                uncommitted: false,
            }),
            AnchorState::Edited(_) => reasons.push(Reason::AnchorChanged {
                target: anchor.target.to_string(),
                uncommitted: true,
            }),
            AnchorState::Gone(why) => reasons.push(Reason::AnchorGone {
                target: anchor.target.to_string(),
                why,
            }),
        }
    }
    reasons
}

/// A direct reason and the day it began. Only the ending of a cited document has a day; the state of
/// an anchor or of a citation that does not resolve has none.
type DatedReason = (Reason, Option<NaiveDate>);

/// The day of the last `reaffirm` of `doc` that its `log` holds. A creation or a status change is
/// none: whoever writes a decision on a plan need not know that the plan lost its foundation.
fn confirmed_on(doc: &Doc) -> Option<NaiveDate> {
    let log = &doc.meta.as_ref()?.log;
    log.iter()
        .filter(|item| matches!(item.event, LogEvent::Confirmed { .. }))
        .map(|item| item.date)
        .max()
}

/// Direct (non-transitive) reasons of `doc`: drifted/gone anchors first, then direct `rests_on` /
/// `implements` citations that ended after `status_since`, are ambiguous, missing, or unreadable.
fn own_reasons_of_doc(
    set: &DocSet,
    doc: &Doc,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<DatedReason> {
    let anchors = match &doc.meta {
        Some(meta) => meta.anchors.as_slice(),
        None => doc.doc_anchors.as_slice(),
    };
    let since = doc.meta.as_ref().map(|m| m.status_since);
    let mut reasons: Vec<DatedReason> = anchor_list_reasons(anchors, hash)
        .into_iter()
        .map(|reason| (reason, None))
        .collect();
    for (_edge, key) in foundation_edges(set, doc) {
        let undated = match set.doc_of(&key) {
            Ok(cited) => {
                if let Some((how, on)) = ended_after(cited, since) {
                    reasons.push((Reason::RestsOnEnded { key, how }, Some(on)));
                }
                continue;
            }
            Err(Resolution::Many(paths)) => Reason::RestsOnAmbiguous {
                key,
                count: paths.len(),
            },
            Err(Resolution::None) => Reason::RestsOnMissing { key },
            Err(Resolution::One(path)) => Reason::RestsOnUnreadable {
                key,
                why: set.unreadable(path).unwrap_or(NOT_LOADED).to_string(),
            },
        };
        reasons.push((undated, None));
    }
    reasons
}

/// Shortest cycle-safe provenance chain from `first_doc` (`first_key`), which `start` cites, to an
/// active upstream document (including `first_doc` itself at distance 0) that has a direct
/// root-cause `Reason`.
///
/// An ending is a cause only when it is later than every confirmation on the path ([`confirmed_on`]),
/// that of `start` included: whoever confirmed an entry after a foundation ended judged it as it
/// stands now. So
/// `reaffirm` clears a chain whose root is an entry of a kind that no verb reaffirms. A cause with
/// no day (a changed anchor, a citation that does not resolve) is cleared only at its own document.
fn shortest_upstream_suspect(
    set: &DocSet,
    start: &Doc,
    first_key: &Key,
    first_doc: &Doc,
    own_cache: &mut BTreeMap<Key, Vec<DatedReason>>,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Option<(Vec<Key>, String)> {
    // The latest confirmation on the way to each document met so far. A later path to it with an
    // earlier one is walked again: it can carry an ending that the first path had cleared.
    let mut visited: BTreeMap<Key, Option<NaiveDate>> = BTreeMap::from([(start.key.clone(), None)]);
    let mut queue: VecDeque<(Key, &Doc, Vec<Key>, Option<NaiveDate>)> = VecDeque::from([(
        first_key.clone(),
        first_doc,
        Vec::new(),
        confirmed_on(start),
    )]);
    while let Some((key, doc, via, before)) = queue.pop_front() {
        if !doc_transmits_drift(doc) {
            continue;
        }
        let confirmed = before.max(confirmed_on(doc));
        if visited.get(&key).is_some_and(|seen| *seen <= confirmed) {
            continue;
        }
        visited.insert(key, confirmed);
        let own = own_cache
            .entry(doc.key.clone())
            .or_insert_with(|| own_reasons_of_doc(set, doc, hash));
        if let Some((cause, _)) = own.iter().find(|(_, on)| on.is_none() || *on > confirmed) {
            return Some((via, cause.to_string()));
        }
        for (_edge, next_key) in foundation_edges(set, doc) {
            if let Ok(next_doc) = set.doc_of(&next_key) {
                let mut next_via = via.clone();
                next_via.push(next_key.clone());
                queue.push_back((next_key, next_doc, next_via, confirmed));
            }
        }
    }
    None
}

/// Judge any document or entry `doc` of `set` (decisions, laws, memories, fragments, specs, and
/// open tasks) with cycle-safe multi-hop `SUSPECT` propagation along `rests_on` and `implements`.
///
/// Direct reasons come first (changed/gone anchors, then direct citations that ended after
/// `status_since`, are ambiguous, missing, or unreadable), followed by multi-hop transitive
/// upstream `SUSPECT` reasons reporting the shortest provenance chain to the root cause
/// ([`shortest_upstream_suspect`]: an ending before a confirmation on the chain is no cause).
/// Cycles terminate cleanly without false `SUSPECT` findings. Never mutates files on disk.
pub fn assess(set: &DocSet, doc: &Doc, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> State {
    let anchors = match &doc.meta {
        Some(meta) => meta.anchors.as_slice(),
        None => doc.doc_anchors.as_slice(),
    };
    let since = doc.meta.as_ref().map(|m| m.status_since);
    let mut own_cache: BTreeMap<Key, Vec<DatedReason>> = BTreeMap::new();
    let mut reasons: Vec<Reason> = own_reasons_of_doc(set, doc, hash)
        .into_iter()
        .map(|(reason, _)| reason)
        .collect();

    for (rel, cited_key) in foundation_edges(set, doc) {
        let Ok(cited) = set.doc_of(&cited_key) else {
            continue;
        };
        if ended_after(cited, since).is_some() {
            continue;
        }
        if let Some((via, cause)) =
            shortest_upstream_suspect(set, doc, &cited_key, cited, &mut own_cache, hash)
        {
            reasons.push(Reason::RestsOnSuspect {
                rel,
                key: cited_key,
                via,
                cause,
            });
        }
    }
    if !reasons.is_empty() {
        State::Suspect(reasons)
    } else if anchors.is_empty() {
        State::Unanchored
    } else {
        State::Fresh
    }
}

/// Judge any entry by its anchors alone, whatever its kind: [`State::Suspect`] with the reasons of
/// [`anchor_reasons`] when one anchor changed or is gone, else [`State::Unanchored`] when the entry
/// holds none, else [`State::Fresh`]. It reads no citation, so a kind that is not a decision
/// (a law, a gotcha) has no reason 3.
pub fn assess_anchors(meta: &EntryMeta, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> State {
    let reasons = anchor_reasons(meta, hash);
    if !reasons.is_empty() {
        State::Suspect(reasons)
    } else if meta.anchors.is_empty() {
        State::Unanchored
    } else {
        State::Fresh
    }
}

/// The target of the document's `**Superseded by:**` line (the first, when there are several).
pub fn successor(doc: &Doc) -> Option<Key> {
    labelled_targets(doc, SUPERSEDED_BY).next().cloned()
}

/// What `key` replaced, what replaced it, and so on: predecessors through `**Supersedes:**`, then
/// `key`, then successors through `**Superseded by:**`, or, when a decision has none, through the one
/// decision that names it in `**Supersedes:**`, oldest first, each key once. A key that
/// names one document is followed as before; when several documents share the key, the one
/// decision among them is followed ([`DocSet::decision_of`]: a plan that shares a decision's stem
/// does not hide it). A dangling or ambiguous link ends the walk there.
pub fn chain(set: &DocSet, key: &Key) -> Vec<Key> {
    let mut seen: BTreeSet<Key> = BTreeSet::from([key.clone()]);
    let mut out = Vec::new();
    let start = set.decision_of(key);
    if let Some(doc) = start {
        predecessors(set, doc, &mut seen, &mut out);
    }
    out.push(key.clone());
    let mut current = start;
    while let Some(next) =
        current.and_then(|doc| successor(doc).or_else(|| sole_replacement(set, doc)))
    {
        if !seen.insert(next.clone()) {
            break;
        }
        let Some(doc) = set.decision_of(&next) else {
            break;
        };
        out.push(next);
        current = Some(doc);
    }
    out
}

/// The one decision of the set that names `old` in a `**Supersedes:**` line: the replacement of a
/// decision that carries no `**Superseded by:**` line (a replacement written by hand, or one whose
/// old side was closed without a successor). Two decisions that name `old` are no single
/// replacement, so none is given.
fn sole_replacement(set: &DocSet, old: &Doc) -> Option<Key> {
    let mut named = set.docs.values().filter(|d| {
        DocSet::is_decision(d) && labelled_targets(d, SUPERSEDES).any(|target| target == &old.key)
    });
    let first = named.next()?;
    named.next().is_none().then(|| first.key.clone())
}

/// Append the documents `doc` replaced, each after the documents it replaced: oldest first.
fn predecessors(set: &DocSet, doc: &Doc, seen: &mut BTreeSet<Key>, out: &mut Vec<Key>) {
    for target in labelled_targets(doc, SUPERSEDES) {
        if seen.contains(target) {
            continue;
        }
        if let Some(older) = set.decision_of(target) {
            seen.insert(target.clone());
            predecessors(set, older, seen, out);
            out.push(target.clone());
        }
    }
}

/// What one line of a decision's history says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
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
    /// A field of the decision (`title`, `revisit_by`, `valid` or a declared one) was edited.
    Edited {
        field: String,
    },
    /// The decision `key` was replaced by `by` (written once, on the date it left force).
    SupersededBy {
        by: Key,
    },
}

/// One line of the history of a decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub date: NaiveDate,
    pub key: Key,
    /// The collection the decision sits in, with its box: two boxes may each hold a collection of
    /// one name.
    pub address: Address,
    pub kind: ItemKind,
}

/// The decisions of `set`, with their parsed entry and place: entries of kind `decision` in one of
/// the collection folders `boxes` (`docs/boxes/<box>/<collection>`; every collection when `None`).
/// A folder, not a collection key: two boxes may each hold a collection of one name.
fn decisions<'a>(
    set: &'a DocSet,
    boxes: Option<&'a [String]>,
) -> impl Iterator<Item = (&'a Doc, &'a EntryMeta, &'a Placement)> {
    set.docs.values().filter_map(move |doc| {
        let meta = doc.meta.as_ref().filter(|m| m.entry_kind == DECISION)?;
        let place = doc.placement.as_ref().filter(|p| p.role == Role::Entry)?;
        boxes
            .is_none_or(|dirs| dirs.contains(&place.collection_dir))
            .then_some((doc, meta, place))
    })
}

/// The history items of the decisions in the collection folders `boxes` (every box when `None`),
/// from `since` on (inclusive; every date when `None`): every `log` item as written (a decision
/// whose log holds no creation item gets one `Created` item from its `created` date and the first
/// status its log shows, or its status when the log is empty), and for a superseded decision that
/// names its successor one `SupersededBy` item on the date it left force. Ordered by date, then
/// decision key; one decision's items on one date keep their order of writing.
pub fn items(set: &DocSet, boxes: Option<&[String]>, since: Option<NaiveDate>) -> Vec<Item> {
    let mut out = Vec::new();
    for (doc, meta, place) in decisions(set, boxes) {
        let item = |date: NaiveDate, kind: ItemKind| Item {
            date,
            key: doc.key.clone(),
            address: place.address.clone(),
            kind,
        };
        // A log may hold no creation item (a box that writes none, or a decision that predates
        // its log), so the creation is read from `created` and the first status the log shows.
        if !meta
            .log
            .iter()
            .any(|l| matches!(l.event, LogEvent::Created { .. }))
        {
            // The first status the log shows: an edit shows none, so the first item that does.
            let first = meta
                .log
                .iter()
                .find_map(|l| match &l.event {
                    LogEvent::Changed { from, .. } => Some(from.clone()),
                    LogEvent::Confirmed { status } | LogEvent::Created { status } => {
                        Some(status.clone())
                    }
                    LogEvent::Edited { .. } => None,
                })
                .unwrap_or_else(|| meta.status.clone());
            out.push(item(meta.created, ItemKind::Created { status: first }));
        }
        for logged in &meta.log {
            let kind = match &logged.event {
                LogEvent::Created { status } => ItemKind::Created {
                    status: status.clone(),
                },
                LogEvent::Changed { from, to } => ItemKind::Changed {
                    from: from.clone(),
                    to: to.clone(),
                },
                LogEvent::Confirmed { status } => ItemKind::Confirmed {
                    status: status.clone(),
                },
                LogEvent::Edited { field } => ItemKind::Edited {
                    field: field.clone(),
                },
            };
            out.push(item(logged.date, kind));
        }
        if meta.status == SUPERSEDED {
            if let (Some(by), Some(date)) = (successor(doc), ended_on(meta)) {
                out.push(item(date, ItemKind::SupersededBy { by }));
            }
        }
    }
    out.retain(|i| since.is_none_or(|s| i.date >= s));
    // A stable sort: the items of one decision on one date stay in the order they were pushed.
    out.sort_by(|a, b| (a.date, &a.key).cmp(&(b.date, &b.key)));
    out
}

/// Whether `meta` was in force on `date`, replaying status transitions across `meta.log` so
/// demotions (`accepted -> proposed`) take the decision out of force until a subsequent move back
/// into an in-force status on or before `date`.
fn was_in_force_on(meta: &EntryMeta, date: NaiveDate) -> bool {
    if date < meta.created {
        return false;
    }
    let initial = meta.log.iter().find_map(|l| match &l.event {
        LogEvent::Created { status } | LogEvent::Confirmed { status } => Some(status.as_str()),
        LogEvent::Changed { from, .. } => Some(from.as_str()),
        LogEvent::Edited { .. } => None,
    });
    let Some(initial_status) = initial else {
        if meta.status == PROPOSED {
            return false;
        }
        if is_ending(&meta.status) {
            let ended_date = meta.closed.unwrap_or(meta.status_since);
            return date < ended_date;
        }
        return is_in_force_status(&meta.status);
    };

    let mut status_on_date = initial_status;
    let mut last_logged_status = initial_status;
    for item in &meta.log {
        let next = match &item.event {
            LogEvent::Created { status } | LogEvent::Confirmed { status } => Some(status.as_str()),
            LogEvent::Changed { to, .. } => Some(to.as_str()),
            LogEvent::Edited { .. } => None,
        };
        if let Some(st) = next {
            last_logged_status = st;
            if item.date <= date {
                status_on_date = st;
            }
        }
    }
    // Reconcile unlogged hand-edits where frontmatter `status` differs from the last logged status.
    if last_logged_status != meta.status.as_str() {
        let unlogged_date = if is_ending(&meta.status) {
            meta.closed.unwrap_or(meta.status_since)
        } else {
            meta.status_since
        };
        if date >= unlogged_date {
            status_on_date = meta.status.as_str();
        }
    }
    is_in_force_status(status_on_date)
}

/// The decisions of the collection folders `boxes` (every box when `None`) that were in force on
/// `date`: in an in-force status on `date` (`proposed` decisions enter force when accepted and
/// leave force while demoted back to `proposed` or after `superseded`/`dropped`/`promoted`).
/// A decision archived in force counts. Ordered by key.
pub fn in_force_at(set: &DocSet, boxes: Option<&[String]>, date: NaiveDate) -> Vec<Key> {
    let mut keys: Vec<Key> = decisions(set, boxes)
        .filter(|(_, meta, _)| was_in_force_on(meta, date))
        .map(|(doc, _, _)| doc.key.clone())
        .collect();
    keys.sort();
    keys
}

/// The local keys this document rests on (via `**Rests on:**`, alias `**Assumes:**`, or inverse
/// `**Supports:**` written on another document in `set`), each once in deterministic order.
pub fn rests_on_in(set: &DocSet, doc: &Doc) -> Vec<Key> {
    foundation_edges(set, doc)
        .into_iter()
        .filter_map(|(edge, key)| (edge == SuspectEdge::RestsOn).then_some(key))
        .collect()
}

/// The local keys this document cites directly on `**Rests on:**` (or `**Assumes:**`) lines, each
/// once and in the order written. A citation of the document itself is left out.
pub fn rests_on(doc: &Doc) -> Vec<Key> {
    let empty = BTreeSet::new();
    let mut seen = BTreeSet::new();
    doc.relations
        .iter()
        .filter(|r| {
            classify_relation_label(&r.label, &empty).is_some_and(|res| {
                res.canonical_rel == "rests_on" && res.direction == RelationDirection::Forward
            })
        })
        .filter_map(local_target)
        .filter(|key| **key != doc.key)
        .filter(|key| seen.insert(*key))
        .cloned()
        .collect()
}

/// Symmetric `conflicts_with` targets (including aliases `contradicts` and `excludes`) for `doc`
/// across `set` where BOTH `doc` and the counterpart are still live/pending (not `dropped`,
/// `superseded`, `promoted`, or closed). Sorted and unique.
pub fn conflicts_with(set: &DocSet, doc: &Doc) -> Vec<Key> {
    if !doc_transmits_drift(doc) {
        return Vec::new();
    }
    let counterpart_alive = |other_key: &Key| -> bool {
        let target_doc = set
            .doc_of(other_key)
            .ok()
            .or_else(|| set.decision_of(other_key));
        target_doc.is_some_and(doc_transmits_drift)
    };
    let empty = BTreeSet::new();
    let is_conflict_label = |label: &str| {
        classify_relation_label(label, &empty)
            .is_some_and(|res| res.canonical_rel == "conflicts_with")
    };
    let mut out = BTreeSet::new();
    for r in &doc.relations {
        if is_conflict_label(&r.label) {
            if let Some(target) = local_target(r).filter(|k| **k != doc.key) {
                if counterpart_alive(target) {
                    out.insert(target.clone());
                }
            }
        }
    }
    for other in set.docs.values() {
        if other.key == doc.key || !doc_transmits_drift(other) {
            continue;
        }
        for r in &other.relations {
            if is_conflict_label(&r.label) && local_target(r) == Some(&doc.key) {
                out.insert(other.key.clone());
            }
        }
    }
    out.into_iter().collect()
}

/// Subset of [`conflicts_with`] where BOTH `doc` and the conflicting target entry are currently
/// `in_force`.
pub fn active_conflicts(set: &DocSet, doc: &Doc) -> Vec<Key> {
    let self_in_force = doc.meta.as_ref().is_some_and(in_force);
    if !self_in_force {
        return Vec::new();
    }
    conflicts_with(set, doc)
        .into_iter()
        .filter(|other_key| {
            let target_doc = set
                .doc_of(other_key)
                .ok()
                .or_else(|| set.decision_of(other_key));
            target_doc
                .and_then(|d| d.meta.as_ref())
                .is_some_and(in_force)
        })
        .collect()
}

/// The local keys this document cites on `**Supersedes:**` lines, each once and in the order
/// written. A citation of the document itself is left out.
pub fn supersedes(doc: &Doc) -> Vec<Key> {
    let mut seen = BTreeSet::new();
    labelled_targets(doc, SUPERSEDES)
        .filter(|key| **key != doc.key)
        .filter(|key| seen.insert(*key))
        .cloned()
        .collect()
}

/// The targets of the decision's `**Supersedes:**` lines that are decisions still in force: the
/// supersession was written but the old decision was not closed. A target that names no single
/// loaded decision (see [`DocSet::decision_of`]; a plan or a spec that shares the key's stem does
/// not hide the decision) is not named. Each target once, in the order written.
pub fn supersedes_target_live(set: &DocSet, doc: &Doc) -> Vec<Key> {
    let mut seen = BTreeSet::new();
    labelled_targets(doc, SUPERSEDES)
        .filter(|target| seen.insert(*target))
        .filter(|target| {
            set.decision_of(target).is_some_and(|old| {
                DocSet::is_decision(old) && old.meta.as_ref().is_some_and(in_force)
            })
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
