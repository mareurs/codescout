//! The protections a memory mutation owes, in one place both callers reach.
//!
//! **Why this module exists rather than a method on [`MemoryStore`].** The store's
//! primitive preserves predecessor bytes and serializes writes, while deliberately
//! retaining wholesale replacement without shrink policy for onboarding regeneration.
//! This layer adds caller-facing shrink refusal and anchor updates under the same
//! transaction lease. It was introduced because the policy previously lived inline
//! in one caller and a second caller was added beside it with none:
//!
//! - `POST /api/memories/{topic}` called `store.write` directly — no shrink guard, so a
//!   UI edit could truncate a memory to a fraction of its size with no refusal, and no
//!   anchor re-stamp, so the topic stayed reported `stale` right after being brought
//!   current.
//! - `DELETE /api/memories/{topic}` called `store.delete` directly, leaving the
//!   `.anchors.toml` sidecar orphaned — which the MCP path removes precisely so it stops
//!   surfacing in staleness scans.
//!
//! (`docs/issues/archive/2026-09-08-dashboard-memory-write-bypasses-the-shrink-guard-and-the-anchor-update.md`)
//!
//! Adding the missing calls to the dashboard handler would have fixed both symptoms and
//! left the shape that produced them: two hand-assembled copies, waiting for a third
//! caller to be added without either.
//!
//! **The ordering is the substance, not the grouping.** The shrink guard needs the OLD
//! content, so it must run *before* the write; the anchor update needs the NEW content,
//! so it must run *after*. Those constraints point in opposite directions, which is why
//! "call both from the handler" is a fix that can be written backwards and still compile
//! — guarding nothing while looking guarded. Here they cannot be reordered by a caller.

use super::write_transaction::WriteTransaction;
use crate::error::RecoverableError;
use crate::memory::intent::text::SectionChange;
use crate::memory::{MemoryStore, ShrinkReport};
use std::path::Path;

/// Why a guarded write did not happen.
///
/// The refusal is returned rather than rendered because the two callers owe different
/// remedies: the MCP tool names its `force` parameter, the dashboard answers HTTP. A
/// message composed here would be wrong for one of them.
#[derive(Debug)]
pub enum GuardedWriteError {
    /// The shrink guard refused. Carries the report so the caller can show the numbers.
    Shrink(Box<ShrinkReport>),
    /// The topic would grow past the project's `topic_cap_bytes`. Carries the sizes so the caller
    /// can show them.
    OverCap(Box<CapReport>),
    /// The write itself failed.
    Failed(anyhow::Error),
}

/// The sizes of a write that the topic cap refused, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapReport {
    /// The topic as it is on disk; 0 for a topic that does not exist yet.
    pub before: usize,
    /// The topic as the write would leave it.
    pub after: usize,
    /// The limit the project set.
    pub cap: usize,
}

impl CapReport {
    /// The refusal as a sentence, for a caller that shows it as it is.
    pub fn describe(&self) -> String {
        format!(
            "would grow the topic from {} B to {} B, over the {} B this project allows (`topic_cap_bytes` in [memory] of .codescout/project.toml); \
             a write that does not make the topic larger passes",
            self.before, self.after, self.cap
        )
    }
}

/// `Some` when a write that takes a topic from `before` to `after` bytes crosses `cap` by growing it.
///
/// A topic over the cap may shrink or stay as it is: refusing that would stop the very edit that
/// brings the topic back under the limit.
fn over_cap(before: usize, after: usize, cap: Option<usize>) -> Option<CapReport> {
    let cap = cap?;
    (after > cap && after > before).then_some(CapReport { before, after, cap })
}

impl std::fmt::Display for GuardedWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OverCap(r) => write!(f, "topic cap refused: {}", r.describe()),
            Self::Shrink(r) => write!(f, "shrink guard refused: {r:?}"),
            Self::Failed(e) => write!(f, "{e}"),
        }
    }
}

/// Shrink-check, write, then re-stamp path anchors — the full contract of a memory write.
///
/// `anchor_root` is the project root anchors resolve against, and `None` skips the anchor
/// step. That is not an escape hatch: the private store has no anchors, and a caller that
/// cannot resolve a project root has nothing to resolve them against. It is spelled as an
/// option rather than a bool so a caller cannot ask for anchors without supplying what
/// they need.
///
/// Anchors are seeded beside the file that was actually written (`store.dir()`) rather
/// than from a re-resolved directory. Re-resolving is how the two could disagree.
///
/// Returns non-fatal warnings. Anchor failure does not fail the write — the content is
/// already on disk by then, so reporting it as a failed write would be a lie — but it is
/// returned rather than only logged, because a caller who asked to save something is
/// entitled to know a part of it silently degraded.
///
/// `cap` is the project's `topic_cap_bytes`, `None` for a store that has none (the private store,
/// a member project's). A write that leaves the topic over it and larger than it was is refused
/// as [`GuardedWriteError::OverCap`], before the shrink guard and whatever `force` says.
pub fn guarded_write(
    store: &MemoryStore,
    anchor_root: Option<&Path>,
    topic: &str,
    content: &str,
    force: bool,
    cap: Option<usize>,
) -> Result<Vec<String>, GuardedWriteError> {
    let transaction = WriteTransaction::begin(store, topic).map_err(GuardedWriteError::Failed)?;
    // `force` lifts the shrink guard and not the cap: the cap is a limit the project set, and a
    // flag any caller can pass would make it a suggestion.
    let before = transaction.existing().map_or(0, str::len);
    if let Some(report) = over_cap(before, content.len(), cap) {
        return Err(GuardedWriteError::OverCap(Box::new(report)));
    }
    if !force {
        if let Some(report) = transaction
            .existing()
            .and_then(|old| crate::util::shrink_guard::check(old, content))
        {
            return Err(GuardedWriteError::Shrink(Box::new(report)));
        }
    }
    write_then_anchor(&transaction, anchor_root, content, |root, dir| {
        crate::memory::anchors::update_anchors_on_write(root, dir, topic, content)
    })
}

/// Apply `edit` to one section of an existing topic: read, edit and write under one lease, then
/// merge the anchors of the changed section only.
///
/// The lease is taken before the topic is read and held until the anchors are merged, so two
/// section writes to one topic serialize and the second `edit` is handed the first one's result.
/// A read before the lease would hand both the same document and the second write would erase the
/// first one's section.
///
/// There is no shrink guard: a section verb names the one section it changes, so dropping a
/// section that is most of the topic is the request, not a truncation. The cap does apply: a verb
/// that makes the topic larger and leaves it over `cap` is refused as `OverCap`, as in
/// [`guarded_write`]. A missing topic is refused
/// (`Failed` with a `RecoverableError`) rather than created, because the verbs edit a topic that
/// `memory(action="write")` made. `anchor_root` and the returned warnings mean what they mean in
/// [`guarded_write`].
pub(crate) fn guarded_section_write(
    store: &MemoryStore,
    anchor_root: Option<&Path>,
    topic: &str,
    cap: Option<usize>,
    edit: impl FnOnce(&str) -> anyhow::Result<SectionChange>,
) -> Result<(SectionChange, Vec<String>), GuardedWriteError> {
    let transaction = WriteTransaction::begin(store, topic).map_err(GuardedWriteError::Failed)?;
    let Some(existing) = transaction.existing() else {
        return Err(GuardedWriteError::Failed(
            RecoverableError::with_hint(
                format!(
                    "topic `{topic}` does not exist in {}",
                    store.dir().display()
                ),
                "create it with memory(action=\"write\")",
            )
            .into(),
        ));
    };
    let change = edit(existing).map_err(GuardedWriteError::Failed)?;
    if let Some(report) = over_cap(existing.len(), change.content.len(), cap) {
        return Err(GuardedWriteError::OverCap(Box::new(report)));
    }
    let warnings = write_then_anchor(&transaction, anchor_root, &change.content, |root, dir| {
        crate::memory::anchors::update_anchors_on_section_write(root, dir, topic, &change)
    })?;
    Ok((change, warnings))
}

/// Write `content` under `transaction`'s lease, then run `anchor` with the project root and the
/// pinned store directory the file was written into. The one place both write paths reach the
/// anchor step, so neither can skip it.
///
/// `anchor` failing is a warning, not a failed write: the content is already on disk.
fn write_then_anchor(
    transaction: &WriteTransaction,
    anchor_root: Option<&Path>,
    content: &str,
    anchor: impl FnOnce(&Path, &Path) -> anyhow::Result<()>,
) -> Result<Vec<String>, GuardedWriteError> {
    transaction
        .write(content)
        .map_err(GuardedWriteError::Failed)?;
    let mut warnings = Vec::new();
    if let Some(root) = anchor_root {
        if let Err(e) = anchor(root, transaction.dir()) {
            tracing::warn!("anchor update failed (non-fatal): {e}");
            warnings.push(format!("anchor update failed: {e}"));
        }
    }
    Ok(warnings)
}

/// Delete a memory and the anchor sidecar that outlives it.
///
/// The sidecar is the whole reason this is not `store.delete`. Left behind it orphans and
/// keeps surfacing in staleness scans — a topic that no longer exists, reported stale
/// forever, with nothing to bring current.
///
/// A missing sidecar is success, not an error: most topics never grow one.
pub fn guarded_delete(store: &MemoryStore, topic: &str) -> anyhow::Result<()> {
    let transaction = super::write_transaction::WriteTransaction::begin_delete(store, topic)?;
    transaction.delete()?;
    let sidecar = crate::memory::anchors::anchor_path_for_topic(transaction.dir(), topic);
    match std::fs::remove_file(&sidecar) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!("failed to remove anchor sidecar {}: {e}", sidecar.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::RecoverableError;
    use crate::memory::intent::text::{append_to_section, drop_section};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tempfile::tempdir;

    fn store_in(dir: &Path) -> MemoryStore {
        MemoryStore::from_dir(dir.join(".codescout/memories")).unwrap()
    }

    /// The most calls `retry_on_lock_timeout` makes: the first, and three more.
    const ATTEMPTS: usize = 4;

    /// `call`, again while it fails with the write-lock timeout, up to `ATTEMPTS` calls in all. The
    /// timeout is the designed answer to a contended lease (the tool tells its caller to retry), so a
    /// test that makes two writers contend on purpose must retry it as that caller would; any other
    /// error, and the last timeout, are returned as they are.
    fn retry_on_lock_timeout<T>(
        mut call: impl FnMut() -> Result<T, GuardedWriteError>,
    ) -> Result<T, GuardedWriteError> {
        let mut attempt = 1;
        loop {
            match call() {
                Err(GuardedWriteError::Failed(e))
                    if attempt < ATTEMPTS
                        && e.downcast_ref::<crate::memory::LockTimedOut>().is_some() =>
                {
                    attempt += 1;
                }
                done => return done,
            }
        }
    }

    fn timed_out() -> GuardedWriteError {
        GuardedWriteError::Failed(crate::memory::LockTimedOut.into())
    }

    #[test]
    fn a_lock_timeout_is_retried_until_the_call_succeeds() {
        let mut calls = 0;
        let result = retry_on_lock_timeout(|| {
            calls += 1;
            if calls < 3 {
                Err(timed_out())
            } else {
                Ok(calls)
            }
        });
        assert_eq!(result.unwrap(), 3);
        assert_eq!(calls, 3);
    }

    #[test]
    fn a_lock_timeout_is_given_up_after_the_last_attempt() {
        let mut calls = 0;
        let result = retry_on_lock_timeout(|| -> Result<(), _> {
            calls += 1;
            Err(timed_out())
        });
        assert_eq!(calls, ATTEMPTS);
        assert!(
            matches!(result, Err(GuardedWriteError::Failed(e)) if e.downcast_ref::<crate::memory::LockTimedOut>().is_some()),
            "the last timeout comes back as it is"
        );
    }

    #[test]
    fn an_error_that_is_not_the_lock_timeout_is_not_retried() {
        let mut calls = 0;
        let result = retry_on_lock_timeout(|| -> Result<(), _> {
            calls += 1;
            Err(GuardedWriteError::Failed(anyhow::anyhow!("disk full")))
        });
        assert_eq!(calls, 1);
        assert!(
            matches!(result, Err(GuardedWriteError::Failed(e)) if e.to_string() == "disk full")
        );
    }

    /// Both threads pass a barrier together, and each holds its edit for 150 ms. A read taken
    /// before the lease would give both threads the original document, so neither edit would see
    /// the other's section and the second write would erase the first one's section.
    #[test]
    fn section_write_reads_and_writes_under_one_lease() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        store
            .write("notes", "# Notes\n\n## Start\n\nfirst\n")
            .unwrap();
        let barrier = std::sync::Barrier::new(2);
        let saw_other = AtomicUsize::new(0);

        std::thread::scope(|s| {
            for (mine, other) in [("Alpha", "Beta"), ("Beta", "Alpha")] {
                let (store, barrier, saw_other) = (&store, &barrier, &saw_other);
                s.spawn(move || {
                    barrier.wait();
                    retry_on_lock_timeout(|| {
                        guarded_section_write(store, None, "notes", None, |doc| {
                            if doc.contains(&format!("## {other}")) {
                                saw_other.fetch_add(1, Ordering::SeqCst);
                            }
                            std::thread::sleep(Duration::from_millis(150));
                            append_to_section(doc, mine, &format!("{mine} body"))
                        })
                    })
                    .unwrap();
                });
            }
        });

        let after = store.read("notes").unwrap().unwrap();
        for subject in ["Alpha", "Beta"] {
            assert!(
                after.contains(&format!("## {subject}\n\n{subject} body")),
                "{subject} was lost:\n{after}"
            );
        }
        assert_eq!(
            saw_other.load(Ordering::SeqCst),
            1,
            "the second edit must be handed the first one's write:\n{after}"
        );
    }

    #[test]
    fn section_write_skips_the_shrink_guard_for_a_large_drop() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        let filler: String = (0..40)
            .map(|i| format!("filler line number {i:02} of the big section\n"))
            .collect();
        let before = format!("# T\n\n## Keep\n\nshort\n\n## Big\n\n{filler}");
        store.write("t", &before).unwrap();

        let (change, warnings) =
            guarded_section_write(&store, None, "t", None, |doc| drop_section(doc, "Big")).unwrap();

        let after = store.read("t").unwrap().unwrap();
        assert_eq!(after, change.content);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            after.contains("## Keep") && !after.contains("## Big"),
            "{after}"
        );
        assert!(
            crate::util::shrink_guard::check(&before, &after).is_some(),
            "the fixture must be a drop the whole-topic guard would refuse"
        );
    }

    #[test]
    fn section_write_on_a_missing_topic_names_write() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        let called = std::cell::Cell::new(false);

        let err = guarded_section_write(&store, None, "absent", None, |doc| {
            called.set(true);
            append_to_section(doc, "S", "text")
        })
        .unwrap_err();

        let GuardedWriteError::Failed(e) = err else {
            panic!("expected Failed, got {err}");
        };
        let refusal = e
            .downcast_ref::<RecoverableError>()
            .expect("a missing topic is the caller's mistake: RecoverableError");
        assert!(refusal.message.contains("`absent`"), "{}", refusal.message);
        assert!(
            refusal.message.contains(&store.dir().display().to_string()),
            "{}",
            refusal.message
        );
        assert!(
            refusal
                .hint()
                .is_some_and(|h| h.contains("memory(action=\"write\")")),
            "{refusal}"
        );
        assert!(!called.get(), "the edit must not run on a missing topic");
        assert!(store.read("absent").unwrap().is_none());
    }

    #[test]
    fn section_write_in_the_private_store_writes_no_sidecar() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "fn a() {}").unwrap();
        let store = store_in(root);
        for topic in ["private", "project"] {
            store.write(topic, "# T\n\n## S\n\nbody\n").unwrap();
        }
        let cite = |doc: &str| append_to_section(doc, "S", "see `src/a.rs`");

        guarded_section_write(&store, None, "private", None, cite).unwrap();
        // The control: the same write with an anchor root records the citation.
        guarded_section_write(&store, Some(root), "project", None, cite).unwrap();

        let sidecar = |topic| crate::memory::anchors::anchor_path_for_topic(store.dir(), topic);
        assert!(
            !sidecar("private").exists(),
            "anchor_root None wrote a sidecar"
        );
        assert!(
            sidecar("project").exists(),
            "the control recorded no sidecar"
        );
    }

    #[test]
    fn whole_topic_write_still_refuses_a_shrink_over_half() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        let before: String = (0..20)
            .map(|i| format!("line {i:02} of a document long enough for the guard\n"))
            .collect();
        store.write("t", &before).unwrap();

        let refused = guarded_write(&store, None, "t", "stub\n", false, None);
        assert!(
            matches!(refused, Err(GuardedWriteError::Shrink(_))),
            "{refused:?}"
        );
        assert_eq!(store.read("t").unwrap().unwrap(), before);

        guarded_write(&store, None, "t", "stub\n", true, None).unwrap();
        assert_eq!(store.read("t").unwrap().unwrap(), "stub\n");
    }

    /// A topic of `len` bytes on one line, so the shrink guard (bytes and lines) stays out of it.
    fn topic_of(len: usize) -> String {
        "x".repeat(len)
    }

    // mutation: `guarded_write` ignores `cap`.
    #[test]
    fn a_write_that_grows_a_topic_past_the_cap_is_refused_and_writes_nothing() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        store.write("t", &topic_of(100)).unwrap();

        let refused = guarded_write(&store, None, "t", &topic_of(300), false, Some(200));

        let Err(GuardedWriteError::OverCap(r)) = refused else {
            panic!("expected OverCap, got {refused:?}");
        };
        assert_eq!((r.before, r.after, r.cap), (100, 300, 200));
        assert_eq!(store.read("t").unwrap().unwrap(), topic_of(100));
    }

    // mutation: the refusal drops the `after > before` condition, so it fires on any topic over the cap.
    #[test]
    fn a_write_that_does_not_grow_a_topic_over_the_cap_passes() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        store.write("t", &topic_of(300)).unwrap();

        guarded_write(&store, None, "t", &topic_of(250), false, Some(200)).unwrap();
        assert_eq!(store.read("t").unwrap().unwrap(), topic_of(250));
        // The same size again is not growth either.
        guarded_write(&store, None, "t", &topic_of(250), false, Some(200)).unwrap();
    }

    // mutation: the comparison reads `>=`, so a topic of exactly `cap` bytes is refused.
    #[test]
    fn a_topic_of_exactly_the_cap_is_written() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());

        guarded_write(&store, None, "t", &topic_of(200), false, Some(200)).unwrap();
        let refused = guarded_write(&store, None, "t", &topic_of(201), false, Some(200));
        assert!(
            matches!(refused, Err(GuardedWriteError::OverCap(_))),
            "{refused:?}"
        );
    }

    // mutation: a missing topic counts as no topic, so a first write is never refused.
    #[test]
    fn a_first_write_over_the_cap_is_refused() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());

        let refused = guarded_write(&store, None, "new", &topic_of(300), false, Some(200));

        let Err(GuardedWriteError::OverCap(r)) = refused else {
            panic!("expected OverCap, got {refused:?}");
        };
        assert_eq!(r.before, 0);
        assert!(store.read("new").unwrap().is_none());
    }

    // mutation: a `None` cap is read as zero.
    #[test]
    fn without_a_cap_a_topic_grows_as_far_as_it_likes() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());

        guarded_write(&store, None, "t", &topic_of(50_000), false, None).unwrap();
        assert_eq!(store.read("t").unwrap().unwrap().len(), 50_000);
    }

    // mutation: `force` skips the cap as it skips the shrink guard.
    #[test]
    fn force_lifts_the_shrink_guard_and_not_the_cap() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        store.write("t", &topic_of(100)).unwrap();

        let refused = guarded_write(&store, None, "t", &topic_of(300), true, Some(200));

        assert!(
            matches!(refused, Err(GuardedWriteError::OverCap(_))),
            "{refused:?}"
        );
        assert_eq!(store.read("t").unwrap().unwrap(), topic_of(100));
    }

    // mutation: `guarded_section_write` ignores `cap`.
    #[test]
    fn a_section_verb_that_grows_a_topic_past_the_cap_is_refused_and_writes_nothing() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        let before = "# T\n\n## S\n\nbody\n";
        store.write("t", before).unwrap();

        let refused = guarded_section_write(&store, None, "t", Some(40), |doc| {
            append_to_section(doc, "S", &topic_of(100))
        });

        let Err(GuardedWriteError::OverCap(r)) = refused else {
            panic!("expected OverCap, got {refused:?}");
        };
        assert_eq!((r.before, r.cap), (before.len(), 40));
        assert!(r.after > r.before, "{r:?}");
        assert_eq!(store.read("t").unwrap().unwrap(), before);
    }

    #[test]
    fn a_section_verb_that_shrinks_a_topic_over_the_cap_passes() {
        let dir = tempdir().unwrap();
        let store = store_in(dir.path());
        let big = format!("# T\n\n## Keep\n\nshort\n\n## Big\n\n{}\n", topic_of(300));
        store.write("t", &big).unwrap();

        guarded_section_write(&store, None, "t", Some(100), |doc| drop_section(doc, "Big"))
            .unwrap();

        let after = store.read("t").unwrap().unwrap();
        assert!(
            after.len() < big.len() && !after.contains("## Big"),
            "{after}"
        );
    }
}
