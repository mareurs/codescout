//! The judged entries of one box: what `check` reports, what the hot view flags and what the open
//! view counts. One `judge_box` call is one repository listing; a caller that needs the flags and
//! the counts derives both from that one result.

use std::collections::BTreeMap;

use anyhow::Result;

use super::timeline::{box_views, judge_held, live_supersessions, memoised, Only};
use crate::librarian::identity::key::Key;
use crate::librarian::kg::repo_graph::RepoGraph;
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
    /// `(target, the collection that holds it)` for each `**Supersedes:**` target that is still
    /// in force; the holder is the collection as `codescout box` reads it (`Address::hint_target`).
    pub live_targets: Vec<(Key, String)>,
}

/// Whether the box `loaded` holds an entry of a kind it judges, in force or not.
pub(super) fn holds_judged(loaded: &LoadedCollection) -> bool {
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
pub fn judge_box(graph: &RepoGraph, loaded: &LoadedCollection) -> Result<Vec<Judged>> {
    let hasher = load::WorktreeHasher::new(graph.root());
    let hash = memoised(|target| hasher.hash(target));
    judge_box_with(
        loaded,
        || load::load_for_box(graph, std::slice::from_ref(&loaded.dir)),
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
                        .hint_target();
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
pub fn suspect_reasons(graph: &RepoGraph, loaded: &LoadedCollection) -> BTreeMap<Key, String> {
    reasons_of(&judge_box(graph, loaded).unwrap_or_default())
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
    graph: &RepoGraph,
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
    let Ok(set) = load::load_for_box(graph, &dirs) else {
        return BTreeMap::new();
    };
    let hasher = load::WorktreeHasher::new(graph.root());
    let hash = memoised(|target| hasher.hash(target));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::boxes::judge_fixtures::{anchored, decision, hash_of, law, set};
    use serde_json::json;
    use std::cell::Cell;

    const BOX_README: &str = "---\ntitle: S\nlifetime: ledger\nentry_kinds: [decision, note]\nstatuses: {open: open, done: terminal, superseded: terminal}\ninitial_status: open\n---\nBody.\n";

    /// The ledger `s` of a temp directory, loaded: `readme.md` and the files `(name, text)`.
    fn loaded_box(readme: &str, files: &[(&str, String)]) -> (tempfile::TempDir, LoadedCollection) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("docs/boxes/s/s");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("readme.md"), readme).unwrap();
        for (name, text) in files {
            std::fs::write(folder.join(format!("{name}.md")), text).unwrap();
        }
        let loaded = crate::librarian::lifecycle::collection::load_collection_dir(
            dir.path(),
            "docs/boxes/s/s",
        )
        .unwrap();
        (dir, loaded)
    }

    #[test]
    fn a_box_with_no_decision_is_judged_without_loading_any_document() {
        let note = "---\nentry_kind: note\ntitle: n\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n";
        let (_dir, loaded) = loaded_box(BOX_README, &[("2026-11-01-n", note.to_string())]);
        let judged = judge_box_with(
            &loaded,
            || panic!("a box with no decision lists nothing"),
            &|_| panic!("a box with no decision hashes nothing"),
        )
        .unwrap();
        assert!(judged.is_empty());
        // The same box with a decision does load.
        let (_dir, loaded) = loaded_box(
            BOX_README,
            &[("2026-11-01-d", decision("D", "open", "2026-11-01", "", ""))],
        );
        let loads = Cell::new(0);
        let judged = judge_box_with(
            &loaded,
            || {
                loads.set(loads.get() + 1);
                Ok(set(&[(
                    "docs/boxes/s/s/2026-11-01-d.md".to_string(),
                    decision("D", "open", "2026-11-01", "", ""),
                )]))
            },
            &|_| hash_of('1'),
        )
        .unwrap();
        assert_eq!(loads.get(), 1);
        assert_eq!(judged.len(), 1);
        assert!(judged[0].reasons.is_empty());
    }

    /// `decision_counts` of the box `README` holding `files`, judged with every anchor changed.
    fn counts_of_box(files: &[(&str, String)]) -> Option<(usize, usize)> {
        let (_dir, loaded) = loaded_box(BOX_README, files);
        let docs = set(&files
            .iter()
            .map(|(name, text)| (format!("docs/boxes/s/s/{name}.md"), text.clone()))
            .collect::<Vec<_>>());
        let judged = judge_box_with(&loaded, || Ok(docs), &|_| hash_of('2')).unwrap();
        decision_counts(&loaded, &judged)
    }

    #[test]
    fn the_counts_of_the_open_view_are_the_entries_in_force_and_the_suspect_ones() {
        let stale = decision(
            "Stale",
            "open",
            "2026-11-01",
            &anchored("src/a.rs", '1'),
            "",
        );
        let fresh = decision("Fresh", "open", "2026-11-02", "", "");
        let ended = decision("Ended", "superseded", "2026-11-03", "", "");
        assert_eq!(
            counts_of_box(&[
                ("2026-11-01-stale", stale),
                ("2026-11-02-fresh", fresh),
                ("2026-11-03-ended", ended),
            ]),
            Some((2, 1))
        );
    }

    // mutation: answer `None` when no decision is in force, and the open view loses the line of a box
    // whose decisions have all ended.
    #[test]
    fn a_box_whose_decisions_have_all_ended_still_counts_zero_in_force() {
        let ended = decision("Ended", "superseded", "2026-11-03", "", "");
        assert_eq!(counts_of_box(&[("2026-11-03-ended", ended)]), Some((0, 0)));
    }

    #[test]
    fn a_box_that_holds_no_decision_has_no_counts() {
        let note = "---\nentry_kind: note\ntitle: n\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n";
        assert_eq!(counts_of_box(&[("2026-11-01-n", note.to_string())]), None);
    }

    const LAW_README: &str = "---\ntitle: S\nlifetime: ledger\nentry_kinds: [law]\nanchored_kinds: [law]\njudged_kinds: [law]\nstatuses: {new: open, superseded: terminal, dropped: terminal}\ninitial_status: new\n---\nBody.\n";

    #[test]
    fn a_box_that_judges_a_law_judges_it_and_one_that_does_not_never_loads() {
        let text = law("Keep", "new", "2026-11-01", &anchored("src/a.rs", '1'), "");
        let (_dir, loaded) = loaded_box(LAW_README, &[("2026-11-01-keep", text.clone())]);
        let docs = set(&[(
            "docs/boxes/s/s/2026-11-01-keep.md".to_string(),
            text.clone(),
        )]);
        let judged = judge_box_with(&loaded, || Ok(docs), &|_| hash_of('2')).unwrap();
        assert_eq!(judged.len(), 1);
        assert_eq!(judged[0].reasons, ["anchor src/a.rs changed"]);
        assert!(judged[0].live_targets.is_empty());

        // The same box without `judged_kinds` judges no law: nothing is listed or hashed.
        let plain = LAW_README.replace("judged_kinds: [law]\n", "");
        let (_dir, loaded) = loaded_box(&plain, &[("2026-11-01-keep", text)]);
        let judged = judge_box_with(
            &loaded,
            || panic!("a box that judges no law lists nothing"),
            &|_| panic!("a box that judges no law hashes nothing"),
        )
        .unwrap();
        assert!(judged.is_empty());
    }

    #[test]
    fn a_judged_decision_carries_all_its_reasons_and_the_box_of_a_live_supersession_target() {
        let target = "src/a.rs#f";
        let mine = decision(
            "Mine",
            "open",
            "2026-11-05",
            &anchored(target, '1'),
            "**Supersedes:** [[2026-11-01-far]]",
        );
        let far = decision("Far", "open", "2026-11-01", "", "");
        let (_dir, loaded) = loaded_box(BOX_README, &[("2026-11-05-mine", mine.clone())]);
        let docs = set(&[
            ("docs/boxes/s/s/2026-11-05-mine.md".to_string(), mine),
            ("docs/boxes/o/o/2026-11-01-far.md".to_string(), far),
        ]);
        // The anchor changed: a reason; the target in another box is still in force: a live target.
        let judged = judge_box_with(&loaded, || Ok(docs), &|_| hash_of('2')).unwrap();
        assert_eq!(judged.len(), 1, "only the decisions of this box");
        assert_eq!(judged[0].reasons, ["anchor src/a.rs#f changed"]);
        let (target, holder) = &judged[0].live_targets[0];
        assert_eq!((target.as_str(), holder.as_str()), ("2026-11-01-far", "o"));
    }
    // mutation: the holder of a live target is found with `doc_of`, which refuses a key that a plan
    // shares, so the target is dropped from `check`.
    #[test]
    fn the_box_of_a_live_target_is_named_when_its_key_is_also_a_plan_stem() {
        let mine = decision(
            "Mine",
            "open",
            "2026-11-05",
            "",
            "**Supersedes:** [[2026-11-01-far]]",
        );
        let far = decision("Far", "open", "2026-11-01", "", "");
        let (_dir, loaded) = loaded_box(BOX_README, &[("2026-11-05-mine", mine.clone())]);
        let docs = set(&[
            ("docs/boxes/s/s/2026-11-05-mine.md".to_string(), mine),
            ("docs/boxes/o/o/2026-11-01-far.md".to_string(), far),
            (
                "docs/plans/2026-11-01-far.md".to_string(),
                "---\ntitle: plan\n---\nthe plan\n".to_string(),
            ),
        ]);
        let judged = judge_box_with(&loaded, || Ok(docs), &|_| hash_of('2')).unwrap();
        assert_eq!(judged.len(), 1, "only the decisions of this box");
        let (target, holder) = &judged[0].live_targets[0];
        assert_eq!((target.as_str(), holder.as_str()), ("2026-11-01-far", "o"));
    }

    /// An event section in a decision is that event's own text: its `**Mutates:**` line is no
    /// forward citation of the decision, so a note naming an ended decision makes it no more
    /// suspect than before.
    #[test]
    fn an_event_that_names_an_ended_decision_does_not_make_a_decision_suspect() {
        use crate::librarian::text::event_text::{splice_event, EventText};
        let mine = decision(
            "Mine",
            "open",
            "2026-11-05",
            &anchored("src/a.rs#f", '1'),
            "Body.",
        );
        let far = decision("Far", "superseded", "2026-11-10", "", "");
        let event = EventText {
            id: "ev-1".to_owned(),
            kind: "note".to_owned(),
            created_at_ms: 1_794_637_800_000,
            author: None,
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: vec!["[[2026-11-01-far]]".to_owned()],
            payload: json!({"text": "touches far"}),
        };
        let with_event = splice_event(&mine, &event).unwrap();
        assert_ne!(with_event, mine, "control: the splice wrote");
        let judge = |text: &str| {
            let (_dir, loaded) = loaded_box(BOX_README, &[("2026-11-05-mine", text.to_string())]);
            let docs = set(&[
                (
                    "docs/boxes/s/s/2026-11-05-mine.md".to_string(),
                    text.to_string(),
                ),
                ("docs/boxes/o/o/2026-11-01-far.md".to_string(), far.clone()),
            ]);
            judge_box_with(&loaded, || Ok(docs), &|_| hash_of('1'))
                .unwrap()
                .into_iter()
                .map(|j| j.reasons)
                .collect::<Vec<_>>()
        };
        assert_eq!(judge(&mine), [Vec::<String>::new()], "control: fresh");
        assert_eq!(judge(&with_event), judge(&mine));
    }
}
