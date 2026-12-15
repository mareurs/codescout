//! The box timeline: decisions are lifecycle entries in box folders, and a decision's standing
//! depends on documents in other boxes. `load` is the I/O layer that finds and parses exactly the
//! documents a box's decisions need; the judgements over that document set sit here and are pure:
//! no file, no git, no clock. The only way [`assess`] learns the state of an anchor is the `hash`
//! closure its caller passes.
//!
//! Dates are days, not instants: every comparison is on `NaiveDate`, and "after" means strictly
//! later, as `checks::cited_target_closed` compares.

pub mod load;

use std::collections::BTreeSet;
use std::fmt;

use chrono::NaiveDate;

use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::address::CollectionPath;
use crate::librarian::lifecycle::anchor::{Anchor, AnchorTarget};
use crate::librarian::lifecycle::checks::local_target;
use crate::librarian::lifecycle::entry::EntryMeta;
use crate::librarian::lifecycle::layout::{Placement, Role};
use crate::librarian::lifecycle::log::LogEvent;
use crate::librarian::lifecycle::relations::is_backward;
use load::{AnchorState, Doc, DocSet, Resolution, SUPERSEDED_BY};

/// The status of a decision a successor replaced.
const SUPERSEDED: &str = "superseded";
/// The status of a decision withdrawn without a successor.
const DROPPED: &str = "dropped";
/// The status of a decision whose content moved to a box that lasts (a sprint box ends its
/// decisions so); the decision lives on in the target its `**Promoted to:**` line names.
const PROMOTED: &str = "promoted";
/// The label of the line that names where a promoted entry went.
const PROMOTED_TO: &str = "Promoted to";
/// The label of the line that names what this decision rests on.
const RESTS_ON: &str = "Rests on";
/// The label of the line that names what this decision replaces (a backward label).
const SUPERSEDES: &str = "Supersedes";
/// The `entry_kind` of a decision.
const DECISION: &str = load::DECISION_KIND;
/// Why a cited file reads as unreadable when the loader never tried it.
const NOT_LOADED: &str = "not loaded";

/// Whether the decision is in force: any status except `superseded`, `dropped` and `promoted`. A
/// `done` or `adopted` decision is in force, and so is an archived one.
pub fn in_force(meta: &EntryMeta) -> bool {
    !is_ending(&meta.status)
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

/// The date a decision that is not in force left force. A decision with no dated ending (no log
/// item and no `closed`, which `validate_entry` reports for a terminal status) left force when its
/// status was set, so `status_since` stands in. `None` for a decision in force.
fn ended_on(meta: &EntryMeta) -> Option<NaiveDate> {
    (!in_force(meta)).then(|| left_force_on(meta).unwrap_or(meta.status_since))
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

/// One reason a decision is suspect.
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
    /// A decision this one rests on is suspect for any other reason. One level only.
    RestsOnSuspect { key: Key },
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
            Reason::RestsOnSuspect { key } => {
                write!(f, "rests on [[{key}]], which is suspect")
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

/// The keys a document cites on forward labels, naming this repository, each once and in the
/// order written. A citation of the document itself is left out: a decision cannot rest on itself.
fn forward_citations(doc: &Doc) -> Vec<&Key> {
    let mut seen = BTreeSet::new();
    doc.relations
        .iter()
        .filter(|r| !is_backward(&r.label))
        .filter_map(local_target)
        .filter(|key| **key != doc.key)
        .filter(|key| seen.insert(*key))
        .collect()
}

/// The keys the lines labelled `label` (ignoring ASCII case) cite, naming this repository, in the
/// order written.
fn labelled_targets<'d>(doc: &'d Doc, label: &'d str) -> impl Iterator<Item = &'d Key> {
    doc.relations
        .iter()
        .filter(move |r| r.label.eq_ignore_ascii_case(label))
        .filter_map(local_target)
}

/// How `cited` ended after `since`, when it did. A decision counts by the date it left force, any
/// other document by its `closed` date; both must be strictly later than `since`.
fn ended_after(cited: &Doc, since: NaiveDate) -> Option<Ended> {
    if DocSet::is_decision(cited) {
        let meta = cited.meta.as_ref()?;
        if ended_on(meta)? <= since {
            return None;
        }
        Some(match meta.status.as_str() {
            DROPPED => Ended::Dropped,
            PROMOTED => Ended::PromotedTo(labelled_targets(cited, PROMOTED_TO).next().cloned()),
            _ => Ended::SupersededBy(successor(cited)),
        })
    } else {
        cited
            .closed
            .filter(|closed| *closed > since)
            .map(Ended::Closed)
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

/// The reasons 1 and 2 of a decision, with the citations that name no single loaded document:
/// anchors first, then the citations in the order written. Reason 3 is not among them.
fn own_reasons(
    set: &DocSet,
    doc: &Doc,
    meta: &EntryMeta,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<Reason> {
    let mut reasons = anchor_reasons(meta, hash);
    for key in forward_citations(doc) {
        match set.doc_of(key) {
            Ok(cited) => {
                if let Some(how) = ended_after(cited, meta.status_since) {
                    reasons.push(Reason::RestsOnEnded {
                        key: key.clone(),
                        how,
                    });
                }
            }
            Err(Resolution::Many(paths)) => reasons.push(Reason::RestsOnAmbiguous {
                key: key.clone(),
                count: paths.len(),
            }),
            Err(Resolution::None) => reasons.push(Reason::RestsOnMissing { key: key.clone() }),
            // The key is unique but its file is not in the set: either the loader tried and
            // failed, or the file lies beyond the load depth.
            Err(Resolution::One(path)) => reasons.push(Reason::RestsOnUnreadable {
                key: key.clone(),
                why: set.unreadable(path).unwrap_or(NOT_LOADED).to_string(),
            }),
        }
    }
    reasons
}

/// Judge the decision `doc`, which must be a decision of `set` (any other document gives
/// [`State::Unanchored`], with no reason: the caller has no decision to judge). The caller hands over
/// the document it holds, so a key that another file shares (a decision and a plan with one stem)
/// does not stop the judgement.
///
/// The reasons come in this order: anchors that changed or are gone, then each forward citation
/// that ended after the decision's `status_since`, names two or more documents, names none or
/// cannot be read, then each cited decision in force that is suspect for one of those (reason 3).
/// Reason 3 judges the cited decision without its own reason 3, so it goes one level and a cycle
/// of citations cannot loop. `hash` gives the state of each anchor target in the working tree; it
/// is the only thing that makes this function learn about files.
pub fn assess(set: &DocSet, doc: &Doc, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> State {
    let Some(meta) = doc.meta.as_ref().filter(|_| DocSet::is_decision(doc)) else {
        return State::Unanchored;
    };
    let mut reasons = own_reasons(set, doc, meta, hash);
    for cited_key in forward_citations(doc) {
        let Ok(cited) = set.doc_of(cited_key) else {
            continue;
        };
        let Some(cited_meta) = cited.meta.as_ref().filter(|_| DocSet::is_decision(cited)) else {
            continue;
        };
        if in_force(cited_meta) && !own_reasons(set, cited, cited_meta, hash).is_empty() {
            reasons.push(Reason::RestsOnSuspect {
                key: cited_key.clone(),
            });
        }
    }
    if !reasons.is_empty() {
        State::Suspect(reasons)
    } else if meta.anchors.is_empty() {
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
    /// The collection the decision sits in, by its path below the box.
    pub collection: CollectionPath,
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
            collection: place.address.collection.clone(),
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

/// The decisions of the collection folders `boxes` (every box when `None`) that were in force on
/// `date`: created on or before it, and not left force on or before it. A decision archived in
/// force counts. Ordered by key.
pub fn in_force_at(set: &DocSet, boxes: Option<&[String]>, date: NaiveDate) -> Vec<Key> {
    let mut keys: Vec<Key> = decisions(set, boxes)
        .filter(|(_, meta, _)| meta.created <= date)
        .filter(|(_, meta, _)| ended_on(meta).is_none_or(|ended| ended > date))
        .map(|(doc, _, _)| doc.key.clone())
        .collect();
    keys.sort();
    keys
}

/// The local keys this document cites on `**Rests on:**` lines, each once and in the order
/// written. A citation of the document itself is left out.
pub fn rests_on(doc: &Doc) -> Vec<Key> {
    let mut seen = BTreeSet::new();
    labelled_targets(doc, RESTS_ON)
        .filter(|key| **key != doc.key)
        .filter(|key| seen.insert(*key))
        .cloned()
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
