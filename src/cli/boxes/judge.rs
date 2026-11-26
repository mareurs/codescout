//! The judged entries of one box: what `check` reports, what the hot view flags and what the open
//! view counts. One `judge_box` call is one repository listing; a caller that needs the flags and
//! the counts derives both from that one result.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use super::timeline::{box_views, judge_held, live_supersessions, memoised, Only};
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::anchor::AnchorTarget;
use crate::librarian::lifecycle::collection::LoadedCollection;
use crate::librarian::lifecycle::timeline as judge;
use crate::librarian::lifecycle::timeline::load::{self, AnchorState, DocSet};
use crate::librarian::lifecycle::timeline::State;

/// One entry in force of a box, judged, for `check` and the hot view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub key: Key,
    pub rel_path: String,
    /// Every reason the decision is suspect, as `decisions` words it; empty when it is not.
    pub reasons: Vec<String>,
    /// `(target, the box that holds it)` for each `**Supersedes:**` target that is still in force.
    pub live_targets: Vec<(Key, Key)>,
}

/// Whether the box `loaded` holds an entry of a kind it judges, in force or not.
fn holds_judged(loaded: &LoadedCollection) -> bool {
    let kinds = loaded.schema().judged();
    loaded
        .node()
        .entries
        .iter()
        .any(|e| kinds.contains(&e.meta.entry_kind.as_str()))
}

/// The entries in force of the box `loaded` that it judges, judged against the working tree, newest
/// first. Only the box's own entries: an entry of another box is that box's. The documents come from
/// `load_for_box`, so a citation into another folder is followed. A box whose tree holds no
/// judged entry costs no repository listing: the answer is empty and nothing is read.
pub fn judge_box(root: &Path, loaded: &LoadedCollection) -> Result<Vec<Judged>> {
    let hash = memoised(|target| load::hash_in_worktree(root, target));
    judge_box_with(
        loaded,
        || load::load_for_box(root, std::slice::from_ref(&loaded.dir)),
        &hash,
    )
}

pub(super) fn judge_box_with(
    loaded: &LoadedCollection,
    load_set: impl FnOnce() -> Result<DocSet>,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Result<Vec<Judged>> {
    if !holds_judged(loaded) {
        return Ok(Vec::new());
    }
    Ok(judge_in(&load_set()?, loaded, hash))
}

/// The entries in force of the box `loaded` that it judges, judged in `set`: the documents of that
/// box and what they cite, already loaded.
fn judge_in(
    set: &DocSet,
    loaded: &LoadedCollection,
    hash: &dyn Fn(&AnchorTarget) -> AnchorState,
) -> Vec<Judged> {
    let kinds = loaded.schema().judged();
    let only: Only = (loaded.address.collection.clone(), loaded.dir.clone());
    let views = box_views(set, Some(&only), &kinds);
    let Some(view) = views.first() else {
        return Vec::new();
    };
    view.held
        .iter()
        .filter(|h| judge::in_force(h.meta))
        .map(|h| Judged {
            key: h.doc.key.clone(),
            rel_path: h.doc.rel_path.clone(),
            reasons: match judge_held(set, h, hash) {
                State::Suspect(reasons) => reasons.iter().map(ToString::to_string).collect(),
                State::Fresh | State::Unanchored => Vec::new(),
            },
            live_targets: live_supersessions(set, h)
                .into_iter()
                .filter_map(|target| {
                    let holder = set
                        .decision_of(&target)?
                        .placement
                        .as_ref()?
                        .address
                        .collection
                        .clone();
                    Some((target, holder))
                })
                .collect(),
        })
        .collect()
}

/// The first reason of each suspect entry of `judged`, by entry key: what the hot view flags.
pub fn reasons_of(judged: &[Judged]) -> BTreeMap<Key, String> {
    judged
        .iter()
        .filter_map(|j| Some((j.key.clone(), j.reasons.first()?.clone())))
        .collect()
}

/// [`reasons_of`] the entries of the box `loaded`. A box that holds no judged entry costs no
/// repository listing. When the documents cannot be read (no git, an unreadable tracker file) the
/// map is empty: the hot view then shows no flag rather than failing, and `check` is what names the
/// cause.
pub fn suspect_reasons(root: &Path, loaded: &LoadedCollection) -> BTreeMap<Key, String> {
    reasons_of(&judge_box(root, loaded).unwrap_or_default())
}

/// `(in force, suspect)` of `judged`, the entries of the box `loaded`, for the open view; `None`
/// when the box holds no entry of a judged kind. A box whose entries have all ended counts
/// `(0, 0)`, so its line stays.
pub fn decision_counts(loaded: &LoadedCollection, judged: &[Judged]) -> Option<(usize, usize)> {
    if judged.is_empty() && !holds_judged(loaded) {
        return None;
    }
    let suspect = judged.iter().filter(|j| !j.reasons.is_empty()).count();
    Some((judged.len(), suspect))
}

/// [`suspect_reasons`] of several boxes, by folder, from one repository listing: the views that
/// show many boxes (the root and a whole box) judge each box that holds a judged entry from the
/// one set of documents. A box that holds none is absent, and when the documents cannot be read
/// every box is absent: each box's own view names the cause.
pub fn suspects_by_box(
    root: &Path,
    boxes: &[&LoadedCollection],
) -> BTreeMap<String, BTreeMap<Key, String>> {
    let judged: Vec<&LoadedCollection> = boxes
        .iter()
        .copied()
        .filter(|loaded| holds_judged(loaded))
        .collect();
    if judged.is_empty() {
        return BTreeMap::new();
    }
    let dirs: Vec<String> = judged.iter().map(|loaded| loaded.dir.clone()).collect();
    let Ok(set) = load::load_for_box(root, &dirs) else {
        return BTreeMap::new();
    };
    let hash = memoised(|target| load::hash_in_worktree(root, target));
    judged
        .into_iter()
        .map(|loaded| {
            (
                loaded.dir.clone(),
                reasons_of(&judge_in(&set, loaded, &hash)),
            )
        })
        .collect()
}
