//! The dual-write contract for entry writes: **file first, then catalog, with an explicit
//! partial-failure result.**
//!
//! An entry write lands in the committed markdown (the section that defines its token, and the
//! ledger's high-water mark when the caller asks for it) and in the machine-local catalog (the
//! artifact row's content columns, and whatever else the caller stages in the same transaction).
//! The catalog `COMMIT` is the durable step and the `IMMEDIATE` transaction is the allocation
//! lock, so the order is: stage rows in the open transaction, [`write_entry_into_ledger`] (which
//! writes the file and records the bytes it wrote on the artifact row), then
//! [`commit_after_file_write`]. A failed commit restores the file only when it still holds the
//! bytes this call wrote, and otherwise says by name what reached disk.
//!
//! Writers that keep a different order (`doc(update)`, `doc(create)`, `event_create`,
//! `doc(augment)`) are not routed through here; each already reports its own partial state.

use crate::librarian::text::entry_section::PendingSection;
use crate::librarian::text::twin_write::{
    document_label, entry_text, entry_write_failed, restore_section_after_failed_commit,
    without_path, SectionRollback,
};
use crate::librarian::tools::LibrarianRecoverableError;
use anyhow::Result;

/// What one entry write put on disk: the file, its bytes before the call, and the bytes this call
/// wrote. Kept so a FAILED COMMIT can be compensated.
#[derive(Debug, Clone)]
pub(crate) struct FileWrite {
    pub path: std::path::PathBuf,
    pub before: String,
    pub after: String,
    /// Whether `after` carries an entry section. `false` means the write put only the committed
    /// high-water mark on disk, so a failed commit has no section for the caller to delete.
    pub section_written: bool,
}

/// Bring an artifact row's content columns up to bytes this transaction just wrote to its
/// file, so the catalog does not fall behind the file it describes.
///
/// The prose allocator edits such a file (the high-water mark, plus a section and its index
/// row). `doc(action="update")` refreshes `file_sha256` and `file_mtime` when it writes; a write
/// that did not would leave `doctor` reporting `row_behind_file` until a `reindex`. It runs inside the caller's transaction, so a rollback takes the
/// refresh with it and the row keeps describing whatever a failed commit restores.
/// docs/issues/archive/2026-09-28-update-entry-snapshot-resync-leaves-the-catalog-row-behind-its-file.md
pub(crate) fn record_written_file(
    tx: &rusqlite::Transaction<'_>,
    artifact_id: &str,
    path: &str,
    written: &str,
) -> Result<()> {
    // Same derivation as `doc(action="update")`: the file's own mtime in milliseconds,
    // falling back to now only when the filesystem cannot report one.
    let file_mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    tx.execute(
        "UPDATE artifact SET file_sha256 = ?1, file_mtime = ?2 WHERE id = ?3",
        rusqlite::params![
            crate::librarian::util::sha_of_bytes(written.as_bytes()),
            file_mtime,
            artifact_id
        ],
    )?;
    Ok(())
}

/// Write entry `<id_prefix>-<num>` into the document at `path` (whose current text is `doc`) in
/// ONE file write, then record the written bytes on the artifact row inside `tx`.
///
/// * `write_mark`: sets the committed mark to `max(frontmatter_mark, num)` with
///   `upsert_int_line`. A document with no frontmatter block is refused, with nothing written.
/// * `section`: spliced at the ledger's own heading level (`2` only as a declared default).
/// * The bytes are [`entry_text`]'s, and a failed write is [`entry_write_failed`]'s refusal.
/// * The write goes through `write_catalogued_file`, which refuses a link and a path outside
///   the managed roots; the refusal happens with `tx` still open, so the caller's staged rows
///   roll back with it.
///
/// Returns the [`FileWrite`] the caller hands to [`commit_after_file_write`]. `caller` names the
/// calling tool in refusal text.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_entry_into_ledger(
    tx: &rusqlite::Transaction<'_>,
    roots: &[std::path::PathBuf],
    artifact_id: &str,
    path: &std::path::Path,
    doc: &str,
    id_prefix: &str,
    num: u64,
    section: Option<&PendingSection>,
    write_mark: bool,
    caller: &str,
) -> Result<FileWrite> {
    let label = document_label(path);
    let text = entry_text(doc, &label, id_prefix, num, section, write_mark, caller)?;
    crate::librarian::util::write_catalogued_file(roots, path, &text)
        .map_err(|e| entry_write_failed(e, path, &label, write_mark, caller))?;
    record_written_file(tx, artifact_id, &path.to_string_lossy(), &text)?;
    Ok(FileWrite {
        path: path.to_path_buf(),
        before: doc.to_string(),
        after: text,
        section_written: section.is_some(),
    })
}

/// What a retry does with a section that a failed call left on disk, and so what the failed
/// call's hint tells the caller to do about it. Only a SECTION write has such a remedy; a
/// write that carried only the high-water mark says "safe to retry", except under
/// [`RetryRule::AdoptedOrphan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetryRule {
    /// The retry cannot be trusted to find it, so the caller deletes the section first. The
    /// prose path's "recorded" test is one per-prefix maximum, which a peer's later reservation
    /// can raise past the orphan, so there the orphan can look recorded without being so.
    DeleteFirst,
    /// The call ADOPTED a section an earlier failed call left, and its own commit failed. The
    /// section is in the file whatever this call wrote (nothing, or only the mark), so no branch
    /// may say "safe to retry": the remedy is [`RetryRule::DeleteFirst`]'s, for every outcome
    /// of the rollback. Used by the prose path only; the params path re-adopts on a retry.
    AdoptedOrphan,
}

/// Commit `tx`. NOT a bare `tx.commit()?`: the commit is the one failure that lands AFTER the
/// file is already on disk, and the bare error answers "did anything happen?" with silence,
/// inviting the retry that duplicates the section. On a commit error the file is restored to
/// `before` only when it still holds `after`, and the returned `LibrarianRecoverableError` names
/// what reached disk and what did not (the document by [`document_label`]) and which remedy
/// applies. `retry` says what a retry does with a section that could not be restored.
/// docs/issues/archive/2026-09-11-doc-update-writes-the-file-then-fails-the-catalog-and-reports-only-the-failure.md
pub(crate) fn commit_after_file_write(
    tx: rusqlite::Transaction<'_>,
    written: Option<&FileWrite>,
    token: &str,
    caller: &str,
    retry: RetryRule,
) -> Result<()> {
    match tx.commit() {
        Ok(()) => Ok(()),
        Err(e) => Err(commit_failed_after_section_write(
            e, token, written, caller, retry,
        )),
    }
}

/// The remedy for a section that is still on disk when a retry cannot be trusted to adopt it:
/// delete it first. "Can", not "will": a retry usually finds the section, and fails to only when
/// the recorded test covers it (a peer's later reservation on the prose path).
fn delete_first_remedy(token: &str) -> String {
    format!(
        "Do NOT retry blind — the next allocation counts the ids already in the body, so a retry \
         can write a SECOND section under a NEW id. Delete the `{token}` section (and its index \
         row, if one was written) first, then retry."
    )
}

/// The catalog `COMMIT` failed. Returns a `RecoverableError` naming both halves — what reached
/// disk and what did not — and, load-bearing, WHICH REMEDY APPLIES.
///
/// The transaction rolls back, so the id is never persisted. A section left on disk
/// therefore pushes the next allocation up by one, because the allocator folds the body's
/// claimed ids in on purpose (`append_entry_skips_ids_already_claimed_by_the_body`) — so a
/// blind retry mints a NEW id and writes a SECOND section. That makes "safe to retry" and
/// "clean up first" opposite instructions, and the bare `rusqlite` error this replaces
/// distinguishes them not at all: it reports the lock and stays silent about the file.
///
/// Note the two branches are not a wording difference. When the rollback succeeded there
/// is nothing to clean up and a retry is simply correct; when it did not, telling the
/// caller to retry produces exactly the duplicate this whole path exists to prevent.
///
/// That holds only when a SECTION was written ([`FileWrite::section_written`]). A write that
/// carried only the high-water mark leaves no section behind, so its remedy is always "safe to
/// retry": the mark running ahead of the catalog costs one skipped integer.
///
/// For a section that stays on disk, `retry` picks the remedy: [`RetryRule::Adopts`] says a
/// retry with the same title, body and cites finds the section and records it (nothing to delete);
/// [`RetryRule::DeleteFirst`] keeps "delete it, then retry"; [`RetryRule::AdoptedOrphan`] gives
/// that same remedy to a call that adopted the section and wrote none, whatever it wrote.
fn commit_failed_after_section_write(
    e: rusqlite::Error,
    token: &str,
    written: Option<&FileWrite>,
    caller: &str,
    retry: RetryRule,
) -> anyhow::Error {
    if retry == RetryRule::AdoptedOrphan {
        // An adopted section is in the file whatever this call wrote (nothing, or only the mark),
        // so none of the branches below may say the retry is safe. A mark this call wrote is put
        // back when the file still holds our bytes; the outcome does not change the remedy, and a
        // mark left ahead of the catalog costs one skipped integer.
        let (place, e) = match written {
            Some(w) => {
                let label = document_label(&w.path);
                let _ = restore_section_after_failed_commit(&w.path, &w.before, &w.after);
                let e = without_path(&e.to_string(), &w.path, &label);
                (label, e)
            }
            None => ("the ledger".to_string(), e.to_string()),
        };
        return LibrarianRecoverableError::with_hint(
            format!("{caller}: the catalog write failed; the adopted section is still in the file"),
            format!(
                "The section for `{token}` was already in {place} when this call found it, and the \
                 catalog COMMIT then failed, so its id was never persisted. This call removed \
                 nothing from the file. {} Underlying error: {e}",
                delete_first_remedy(token)
            ),
        );
    }
    let Some(w) = written else {
        return LibrarianRecoverableError::with_hint(
            format!("{caller}: the catalog write failed"),
            format!(
                "The transaction rolled back and no file was touched, so no id was allocated \
                 and nothing was written. The call is safe to retry as-is. Underlying error: {e}"
            ),
        );
    };
    let label = document_label(&w.path);
    // Every lower-layer error that enters a hint below is stripped of the document's path first
    // (`without_path`): the rusqlite error, and the io error a failed restore carries.
    let e = without_path(&e.to_string(), &w.path, &label);
    let rollback = match restore_section_after_failed_commit(&w.path, &w.before, &w.after) {
        SectionRollback::Failed(io) => SectionRollback::Failed(std::io::Error::other(
            without_path(&io.to_string(), &w.path, &label),
        )),
        other => other,
    };
    if !w.section_written {
        // Only the committed high-water mark reached disk: there is no section to delete, and a
        // mark left ahead of the catalog is safe because the next allocation takes the max and
        // skips one integer. So every branch says the retry is safe.
        return match rollback {
            SectionRollback::Restored => LibrarianRecoverableError::with_hint(
                format!("{caller}: the catalog write failed; the high-water mark was rolled back"),
                format!(
                    "The high-water mark for `{token}` had already been written to {label} when \
                     the catalog COMMIT failed, so its id was never persisted — the mark has been \
                     restored and the file is byte-for-byte what it was before this call. Nothing \
                     to clean up: the call is safe to retry as-is. Underlying error: {e}"
                ),
            ),
            SectionRollback::ForeignChange => LibrarianRecoverableError::with_hint(
                format!(
                    "{caller}: the catalog write failed; the file was changed by another writer \
                     and was left as found"
                ),
                format!(
                    "The high-water mark for `{token}` was written to {label} and the catalog \
                     COMMIT then failed, so its id was never persisted. The mark could NOT be \
                     restored: the file no longer holds the bytes this call wrote, so another \
                     writer has changed it since and restoring would discard their edit. No \
                     section was written, so there is nothing to delete; a mark ahead of the \
                     catalog is safe, and the next allocation skips one integer. The call is \
                     safe to retry as-is. Underlying error: {e}"
                ),
            ),
            SectionRollback::Failed(io) => LibrarianRecoverableError::with_hint(
                format!(
                    "{caller}: the catalog write failed; the high-water mark could not be rolled \
                     back"
                ),
                format!(
                    "The high-water mark for `{token}` was written to {label} and the catalog \
                     COMMIT then failed, so its id was never persisted. Restoring the file also \
                     failed ({io}), so the mark may still be on disk. No section was written, so \
                     there is nothing to delete; a mark ahead of the catalog is safe, and the \
                     next allocation skips one integer. The call is safe to retry as-is. \
                     Underlying error: {e}"
                ),
            ),
        };
    }
    // What the caller does about a section that is still on disk. Only the SECTION branch reads
    // it: the mark-only branch above has no section for either remedy to be about.
    let remedy = match retry {
        RetryRule::DeleteFirst | RetryRule::AdoptedOrphan => delete_first_remedy(token),
    };
    match rollback {
        SectionRollback::Restored => LibrarianRecoverableError::with_hint(
            format!("{caller}: the catalog write failed; the section was rolled back"),
            format!(
                "The section for `{token}` had already been written to {label} when the catalog \
                 COMMIT failed, so its id was never persisted — it has been removed again and \
                 the file is byte-for-byte what it was before this call. Nothing to clean up: \
                 the call is safe to retry as-is. Underlying error: {e}"
            ),
        ),
        SectionRollback::ForeignChange => LibrarianRecoverableError::with_hint(
            format!(
                "{caller}: the catalog write failed; the file was changed by another writer and \
                 was left as found"
            ),
            format!(
                "The section for `{token}` was written to {label} and the catalog COMMIT then \
                 failed, so its id was never persisted. It could NOT be rolled back: the file no \
                 longer holds the bytes this call wrote, so another writer has changed it since \
                 and restoring would discard their edit. {remedy} Underlying error: {e}"
            ),
        ),
        SectionRollback::Failed(io) => LibrarianRecoverableError::with_hint(
            format!("{caller}: the catalog write failed and the section could not be rolled back"),
            format!(
                "The section for `{token}` was written to {label} and the catalog COMMIT then \
                 failed, so its id was never persisted. Rolling the file back also failed \
                 ({io}), so the section is still on disk. {remedy} Underlying error: {e}"
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{get as art_get, upsert as art_upsert};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
    use crate::librarian::text::entry_section::PendingSection;

    const LEDGER: &str = "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
                          ## Template for new entries\n\nboilerplate\n";

    fn row_for(id: &str, path: &std::path::Path) -> ArtifactRow {
        let now = chrono::Utc::now().timestamp_millis();
        let mut art = TestArtifactRowBuilder::new(id)
            .with_kind("tracker")
            .with_title("T")
            .with_created_at(now)
            .with_updated_at(now)
            .with_file_mtime(now)
            .with_file_sha256("abc")
            .build();
        art.abs_path = path.to_path_buf();
        art
    }

    /// Writes `text` to `ledger.md` under `dir` and registers it as artifact `art1`.
    fn fixture(dir: &std::path::Path, cat: &Catalog, text: &str) -> std::path::PathBuf {
        let md = dir.join("ledger.md");
        std::fs::write(&md, text).unwrap();
        art_upsert(cat, &row_for("art1", &md)).unwrap();
        md
    }

    fn pending(title: &str) -> PendingSection {
        PendingSection {
            title: title.to_string(),
            body: "prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        }
    }

    fn row_sha(cat: &Catalog, id: &str) -> String {
        art_get(cat, id)
            .unwrap()
            .expect("the row exists")
            .file_sha256
    }

    fn hint_of(e: anyhow::Error) -> String {
        e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("must be the librarian RecoverableError, so this routes isError:false")
            .hint
            .clone()
            .unwrap_or_default()
    }

    #[test]
    fn one_file_write_carries_the_mark_and_the_section_and_the_row_records_its_sha() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = fixture(dir.path(), &cat, LEDGER);
        let before = LEDGER.to_string();
        let tx = cat.conn.transaction().unwrap();
        let w = write_entry_into_ledger(
            &tx,
            &[],
            "art1",
            &md,
            &before,
            "F",
            1,
            Some(&pending("first")),
            true,
            "test",
        )
        .unwrap();
        tx.commit().unwrap();
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("entry_high_water_F: 1"), "{text}");
        assert_eq!(text.matches("## F-1 — first").count(), 1, "{text}");
        assert_eq!(w.after, text);
        assert_eq!(w.before, before);
        // `sha_of_bytes` is the helper the code under test uses too; the mutation below still
        // turns this red.
        assert_eq!(
            row_sha(&cat, "art1"),
            crate::librarian::util::sha_of_bytes(text.as_bytes())
        );
    }
    // mutation: drop the record_written_file call.

    #[test]
    fn the_mark_never_moves_down() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let doc = "---\nkind: tracker\nentry_prefix: F\nentry_high_water_F: 9\n---\n\n# Ledger\n\n\
                   ## Template for new entries\n\nboilerplate\n";
        let md = fixture(dir.path(), &cat, doc);
        let tx = cat.conn.transaction().unwrap();
        write_entry_into_ledger(
            &tx,
            &[],
            "art1",
            &md,
            doc,
            "F",
            4,
            Some(&pending("first")),
            true,
            "test",
        )
        .unwrap();
        tx.commit().unwrap();
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("entry_high_water_F: 9"), "{text}");
        assert!(!text.contains("entry_high_water_F: 4"), "{text}");
    }
    // mutation: write `num` instead of `max(mark, num)`.

    #[test]
    fn write_mark_false_leaves_the_frontmatter_alone_and_accepts_a_file_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        // No frontmatter block at all.
        let bare = "# Q\n\n## Template\n";
        let md = fixture(dir.path(), &cat, bare);
        let section = PendingSection {
            anchor_heading: "## Template".to_string(),
            ..pending("first")
        };
        let tx = cat.conn.transaction().unwrap();
        write_entry_into_ledger(
            &tx,
            &[],
            "art1",
            &md,
            bare,
            "F",
            1,
            Some(&section),
            false,
            "test",
        )
        .expect("a file without frontmatter takes a section when no mark is asked for");
        tx.commit().unwrap();
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("## F-1 — first"), "{text}");
        assert!(!text.contains("entry_high_water"), "{text}");

        // A file WITH frontmatter keeps its block byte-identical when no mark is asked for.
        std::fs::write(&md, LEDGER).unwrap();
        let tx = cat.conn.transaction().unwrap();
        write_entry_into_ledger(
            &tx,
            &[],
            "art1",
            &md,
            LEDGER,
            "F",
            1,
            Some(&pending("first")),
            false,
            "test",
        )
        .unwrap();
        tx.commit().unwrap();
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(
            text.starts_with("---\nkind: tracker\nentry_prefix: F\n---\n"),
            "{text}"
        );
        assert!(!text.contains("entry_high_water"), "{text}");
    }
    // mutation: ignore `write_mark` -> Err.

    #[test]
    fn a_document_with_no_frontmatter_is_refused_when_the_mark_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let bare = "# Q\n\n## Template\n";
        let md = fixture(dir.path(), &cat, bare);
        let section = PendingSection {
            anchor_heading: "## Template".to_string(),
            ..pending("first")
        };
        let tx = cat.conn.transaction().unwrap();
        let err = write_entry_into_ledger(
            &tx,
            &[],
            "art1",
            &md,
            bare,
            "F",
            1,
            Some(&section),
            true,
            "test",
        )
        .expect_err("a committed mark needs a frontmatter block to live in");
        assert!(
            hint_of(err).contains("frontmatter block"),
            "the hint names the fix"
        );
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            bare,
            "nothing was written"
        );
    }
    // mutation: skip the mark when upsert_int_line returns None -> Ok.

    #[test]
    fn a_prose_commit_failure_restores_the_file_and_says_retry_as_is() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = fixture(dir.path(), &cat, LEDGER);
        // A deferred foreign-key violation raised by the `entry_reservation` INSERT: every
        // statement and the file write succeed, and only the COMMIT fails.
        cat.conn
            .execute_batch(
                "CREATE TABLE commit_tripwire(
                     missing TEXT REFERENCES artifact(id) DEFERRABLE INITIALLY DEFERRED
                 );
                 CREATE TRIGGER commit_tripwire_trg AFTER INSERT ON entry_reservation
                 BEGIN
                     INSERT INTO commit_tripwire(missing) VALUES ('no-such-artifact');
                 END;",
            )
            .unwrap();

        let err = crate::librarian::catalog::augmentation::allocate_entry_id(
            &mut cat,
            "art1",
            "F",
            Some(&pending("first")),
        )
        .unwrap_err();

        assert_eq!(std::fs::read_to_string(&md).unwrap(), LEDGER);
        assert!(hint_of(err).contains("safe to retry as-is"));
    }

    // mutation: put back the bare `tx.commit()?` -> the file keeps `## F-1`.

    // mutation: give `Adopts` and `DeleteFirst` one text.

    fn busy() -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("database is locked".to_string()),
        )
    }

    /// An allocation that writes only the mark (no section supplied) leaves nothing for the
    /// caller to delete, so no branch may send the caller to delete a section or forbid the
    /// retry. A mark left ahead of the catalog is safe: the next allocation takes the max and
    /// skips one integer.
    #[test]
    fn a_mark_only_commit_failure_never_sends_the_caller_to_delete_a_section() {
        // The real path: an allocation with `section = None` whose COMMIT fails.
        let dir = tempfile::tempdir().unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        let md = fixture(dir.path(), &cat, LEDGER);
        cat.conn
            .execute_batch(
                "CREATE TABLE commit_tripwire(
                     missing TEXT REFERENCES artifact(id) DEFERRABLE INITIALLY DEFERRED
                 );
                 CREATE TRIGGER commit_tripwire_trg AFTER INSERT ON entry_reservation
                 BEGIN
                     INSERT INTO commit_tripwire(missing) VALUES ('no-such-artifact');
                 END;",
            )
            .unwrap();
        let err =
            crate::librarian::catalog::augmentation::allocate_entry_id(&mut cat, "art1", "F", None)
                .unwrap_err();
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            LEDGER,
            "the mark is restored"
        );
        let restored = hint_of(err);
        assert!(restored.contains("high-water mark"), "{restored}");
        assert!(
            !restored.contains("section"),
            "no section was written: {restored}"
        );
        assert!(restored.contains("safe to retry"), "{restored}");

        // The two branches the real path cannot reach deterministically: a peer rewrote the
        // file, or the restore itself failed.
        let write = FileWrite {
            path: md.clone(),
            before: LEDGER.to_string(),
            after: LEDGER.replace("entry_prefix: F", "entry_prefix: F\nentry_high_water_F: 1"),
            section_written: false,
        };
        std::fs::write(&md, "a peer's rewrite\n").unwrap();
        let foreign = hint_of(commit_failed_after_section_write(
            busy(),
            "F-1",
            Some(&write),
            "allocate_entry_id",
            RetryRule::DeleteFirst,
        ));
        let missing = FileWrite {
            path: dir.path().join("never-created.md"),
            ..write
        };
        let failed = hint_of(commit_failed_after_section_write(
            busy(),
            "F-1",
            Some(&missing),
            "allocate_entry_id",
            RetryRule::DeleteFirst,
        ));
        for hint in [&foreign, &failed] {
            assert!(
                !hint.contains("Delete the") && !hint.contains("Do NOT retry"),
                "there is no section to delete and a retry is safe: {hint}"
            );
            assert!(hint.contains("safe to retry"), "{hint}");
            assert!(hint.contains("high-water mark"), "{hint}");
        }
    }
    // mutation: ignore `FileWrite::section_written` in `commit_failed_after_section_write`.

    /// A hint names the document by its label and never by an absolute path (spec G6).
    #[test]
    fn a_commit_failure_hint_names_the_document_by_label_and_holds_no_absolute_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        let md = dir.path().join("docs/ledger.md");
        std::fs::write(&md, "a peer's rewrite\n").unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let section = |path: std::path::PathBuf, section_written: bool| FileWrite {
            path,
            before: "before\n".to_string(),
            after: "before\n\n## F-1 — x\n\nprose\n".to_string(),
            section_written,
        };

        // ForeignChange (a peer rewrote the file), for a section write and for a mark-only one.
        for section_written in [true, false] {
            let hint = hint_of(commit_failed_after_section_write(
                busy(),
                "F-1",
                Some(&section(md.clone(), section_written)),
                "append_entry",
                RetryRule::DeleteFirst,
            ));
            assert!(hint.contains("`[[ledger]]`"), "{hint}");
            assert!(!hint.contains(&root), "no absolute path in a hint: {hint}");
        }

        // Failed (the restore could not run): the io error the read door builds names the path
        // it could not read, so the hint must carry the label in its place.
        let missing = dir.path().join("docs/never-created.md");
        for section_written in [true, false] {
            let hint = hint_of(commit_failed_after_section_write(
                busy(),
                "F-1",
                Some(&section(missing.clone(), section_written)),
                "append_entry",
                RetryRule::DeleteFirst,
            ));
            assert!(hint.contains("`[[never-created]]`"), "{hint}");
            assert!(!hint.contains(&root), "no absolute path in a hint: {hint}");
        }
    }
    // mutation: name `w.path.display()` instead of `document_label(&w.path)`; or render the
    // `Failed` io error unscrubbed.

    /// The write-failure refusal of `write_entry_into_ledger` carries the lower layer's error;
    /// the document's own path in it is replaced by the label.
    #[cfg(unix)]
    #[test]
    fn a_write_refusal_names_the_document_by_label_and_not_by_its_directory() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let md = fixture(dir.path(), &cat, LEDGER);
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.md");
        std::fs::write(&victim, LEDGER).unwrap();
        std::fs::remove_file(&md).unwrap();
        std::os::unix::fs::symlink(&victim, &md).unwrap();
        let tx = cat.conn.transaction().unwrap();

        let err = write_entry_into_ledger(
            &tx,
            &[],
            "art1",
            &md,
            LEDGER,
            "F",
            1,
            Some(&pending("first")),
            true,
            "test",
        )
        .unwrap_err();

        let text = format!("{err:#}");
        assert!(
            text.contains("symbolic link"),
            "the refusal still says why: {text}"
        );
        let link_dir = dir.path().to_string_lossy().into_owned();
        assert!(
            !text.contains(&link_dir),
            "no absolute path of the document: {text}"
        );
    }
}
