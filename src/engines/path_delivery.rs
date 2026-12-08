//! The path-delivery chokepoint: the one sequence that turns a file named by a call into the
//! blocks of the engines keyed on [`RetrievalKey::Path`] (`anchored-entries`, `stale-anchors`,
//! `anchor-teach`), and stamps what it showed. `call_content` calls it after an MCP call, and a
//! native-hook caller calls it after a native call. Their stamps share one ledger per principal,
//! the anchored ledger (`crate::tools::anchored_ledger`), so an entry shown on one path is not
//! shown again on the other. Design:
//! `docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md` § D1, D2, D4.

use super::coordinator::{run_post_in, Emission, PostCtx};
use super::{RetrievalKey, ENGINES};
use crate::librarian::lifecycle::anchor::drift::DocDrift;
use crate::librarian::lifecycle::anchored::AnchoredEntry;
use crate::tools::anchored_ledger::with_anchored_ledger;
use crate::tools::guide_ledger::GuideLedger;
use serde_json::Value;
use std::path::Path;

/// What the path engines read about the file a call names, looked up from disk by
/// [`path_facts`].
pub(crate) struct PathFacts {
    /// The file, relative to the root that holds the boxes, with forward slashes.
    pub rel: String,
    /// The live box entries and the live specs and plans anchored at `rel`.
    pub anchored: Vec<AnchoredEntry>,
    /// The drift of the spec or plan at `rel`, when it is one and has drift.
    pub doc_drift: Option<DocDrift>,
    /// `rel`, when the call wrote it, did not hold the write, and it is a live spec or plan
    /// with no anchors.
    pub doc_unanchored: Option<String>,
}

/// The three path lookups for `rel` under `boxes_root`. Blocking: run it off the async runtime.
/// The two document lookups run only for a path in scope of the anchor grammar (a spec or
/// plan), which one string test decides; `lacks_anchors` runs only for a write that was not
/// held. Never fails: a lookup that finds nothing yields an empty field.
pub(crate) fn path_facts(
    boxes_root: &Path,
    rel: &str,
    is_write: bool,
    held_write: bool,
) -> PathFacts {
    path_facts_in(boxes_root, boxes_root, rel, is_write, held_write)
}

/// [`path_facts`] with the file read from its own checkout `own_root`: what rests on `rel`
/// comes from the boxes under `boxes_root`, and the two facts about the file itself (its drift
/// and its missing anchors) from `own_root`. They differ for a file in a linked worktree, whose
/// boxes are the main checkout's.
pub(crate) fn path_facts_in(
    boxes_root: &Path,
    own_root: &Path,
    rel: &str,
    is_write: bool,
    held_write: bool,
) -> PathFacts {
    use crate::librarian::lifecycle::anchor::{document, drift};
    let in_scope = document::in_scope(rel);
    PathFacts {
        rel: rel.to_string(),
        anchored: crate::librarian::lifecycle::anchored::anchored_at(boxes_root, rel),
        doc_drift: in_scope.then(|| drift::doc_drift(own_root, rel)).flatten(),
        doc_unanchored: (in_scope
            && is_write
            && !held_write
            && document::lacks_anchors(own_root, rel))
        .then(|| rel.to_string()),
    }
}

/// Run the [`RetrievalKey::Path`] engines of [`ENGINES`] on `facts`, stamping `ledger`. The
/// returned `deliveries` are filled by [`run_post_in`].
pub(crate) fn deliver_path(facts: &PathFacts, ledger: &mut GuideLedger) -> Emission {
    let null = Value::Null;
    let ctx = PostCtx {
        selector: None,
        value: &null,
        content_topic: None,
        overflowing: false,
        anchored_path: Some(&facts.rel),
        anchored: &facts.anchored,
        doc_drift: facts.doc_drift.as_ref(),
        doc_unanchored: facts.doc_unanchored.as_deref(),
    };
    run_post_in(
        ENGINES.iter().filter(|e| e.key == RetrievalKey::Path),
        &ctx,
        ledger,
    )
}

/// [`deliver_path`] on the anchored ledger of `principal` in `dir`, under its sidecar lock, when
/// both are known; otherwise on `fallback` (an anonymous client keeps its path keys in its
/// in-memory guide ledger).
pub(crate) fn deliver_path_for(
    dir: Option<&Path>,
    principal: Option<&str>,
    facts: &PathFacts,
    fallback: &mut GuideLedger,
) -> Emission {
    match (dir, principal) {
        (Some(dir), Some(principal)) => {
            with_anchored_ledger(dir, principal, |ledger| deliver_path(facts, ledger))
        }
        _ => deliver_path(facts, fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "anchored:notes/notes/e1";

    /// A project root holding the file `src/a.rs` and a box `notes` whose one live entry `e1`
    /// (title `T`) anchors `src/a.rs`; and a separate directory for the ledgers.
    fn project() -> (tempfile::TempDir, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("src/a.rs", "fn a() {}\n");
        write(
            "docs/boxes/notes/notes/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
        );
        let hash = "c".repeat(64);
        write(
            "docs/boxes/notes/notes/e1.md",
            &format!(
                "---\nentry_kind: note\ntitle: T\nstatus: open\nstatus_since: 2026-11-05\n\
                 created: 2026-11-05\nanchors:\n  - \"src/a.rs sha256:{hash}\"\n---\n"
            ),
        );
        (tmp, tempfile::tempdir().unwrap())
    }

    fn facts(root: &Path) -> PathFacts {
        path_facts(root, "src/a.rs", false, false)
    }

    fn text(e: &Emission) -> String {
        e.blocks
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The one block that names the entry `e1`, and nothing else.
    fn assert_delivers_e1(e: &Emission) {
        assert_eq!(e.blocks.len(), 1, "one block: {}", text(e));
        assert!(text(e).contains("- notes/notes e1: T"), "{}", text(e));
    }

    #[test]
    fn the_mcp_path_then_the_verb_path_delivers_once() {
        let (project, ledgers) = project();
        let facts = facts(project.path());
        let mut guide = GuideLedger::default();
        let first = deliver_path_for(Some(ledgers.path()), Some("s1"), &facts, &mut guide);
        assert_delivers_e1(&first);
        // The verb's process holds a fresh guide ledger: only the anchored ledger remembers.
        let mut fresh = GuideLedger::default();
        let second = deliver_path_for(Some(ledgers.path()), Some("s1"), &facts, &mut fresh);
        assert!(
            second.blocks.is_empty(),
            "delivered twice: {}",
            text(&second)
        );
        assert!(
            !guide.contains(KEY) && !fresh.contains(KEY),
            "a keyed principal stamps its anchored ledger, not the fallback"
        );
    }

    #[test]
    fn a_stamp_from_another_process_is_seen() {
        let (project, ledgers) = project();
        with_anchored_ledger(ledgers.path(), "s1", |l| {
            l.insert(KEY.to_string());
        });
        let facts = facts(project.path());
        let e = deliver_path_for(
            Some(ledgers.path()),
            Some("s1"),
            &facts,
            &mut GuideLedger::default(),
        );
        assert!(e.blocks.is_empty(), "the stamp was not seen: {}", text(&e));
    }

    #[test]
    fn two_principals_each_get_the_entry() {
        let (project, ledgers) = project();
        let facts = facts(project.path());
        for principal in ["s1", "s1/agentA"] {
            let e = deliver_path_for(
                Some(ledgers.path()),
                Some(principal),
                &facts,
                &mut GuideLedger::default(),
            );
            assert_delivers_e1(&e);
            let again = deliver_path_for(
                Some(ledgers.path()),
                Some(principal),
                &facts,
                &mut GuideLedger::default(),
            );
            assert!(
                again.blocks.is_empty(),
                "{principal}: delivered twice: {}",
                text(&again)
            );
        }
    }

    #[test]
    fn an_anonymous_client_stamps_its_own_ledger() {
        let (project, _ledgers) = project();
        let facts = facts(project.path());
        let mut guide = GuideLedger::default();
        let e = deliver_path_for(None, None, &facts, &mut guide);
        assert_delivers_e1(&e);
        assert!(guide.contains(KEY), "the fallback holds the stamp");
        let again = deliver_path_for(None, None, &facts, &mut guide);
        assert!(again.blocks.is_empty(), "delivered twice: {}", text(&again));
    }

    #[test]
    fn the_deliveries_name_the_engine_and_its_keys() {
        let (project, ledgers) = project();
        let facts = facts(project.path());
        let e = deliver_path_for(
            Some(ledgers.path()),
            Some("s1"),
            &facts,
            &mut GuideLedger::default(),
        );
        assert_eq!(e.deliveries.len(), 1);
        assert_eq!(e.deliveries[0].engine, "anchored-entries");
        assert_eq!(e.deliveries[0].ledger_keys, vec![KEY.to_string()]);
    }

    #[test]
    fn run_post_no_longer_runs_path_engines() {
        let (project, _ledgers) = project();
        let facts = facts(project.path());
        assert_eq!(facts.anchored.len(), 1, "the fixture anchors one entry");
        let null = Value::Null;
        let ctx = PostCtx {
            selector: None,
            value: &null,
            content_topic: None,
            overflowing: false,
            anchored_path: Some(&facts.rel),
            anchored: &facts.anchored,
            doc_drift: None,
            doc_unanchored: None,
        };
        let mut ledger = GuideLedger::mid_session();
        let e = super::super::coordinator::run_post(&ctx, &mut ledger);
        assert!(
            e.deliveries.iter().all(|d| d.engine != "anchored-entries"),
            "run_post ran a path engine"
        );
        assert!(!ledger.contains(KEY), "run_post stamped a path key");
    }
}
