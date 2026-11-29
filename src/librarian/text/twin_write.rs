//! The text half of the dual-write contract for entry writes: the bytes an entry write puts in
//! the committed markdown, the label that names a document in output, the refusal texts, and the
//! undo of a text twin whose catalog write failed. The functions read and write no database.
//!
//! The database half (`catalog::dual_write`) stages rows in a transaction, writes the file with
//! [`entry_text`]'s bytes and commits; this half is what it and the derived writers share.

use crate::librarian::text::entry_section::{
    body_entry_heading_level, entry_high_water_key, splice_pending_section, PendingSection,
};
use crate::librarian::tools::LibrarianRecoverableError;
use anyhow::Result;
use serde_json::Value;

/// A document named the way output may name it: its grammar form `` `[[key]]` `` when the git
/// root and [`key_of`](crate::librarian::identity::key::key_of) give a key, else the file name.
/// Never an absolute path.
pub(crate) fn document_label(abs_path: &std::path::Path) -> String {
    let name = abs_path.file_name().map_or_else(
        || abs_path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let Some(root) = crate::librarian::current_project::lookup_git_root(abs_path) else {
        return name;
    };
    abs_path
        .strip_prefix(&root)
        .ok()
        .and_then(|rel| crate::librarian::identity::key::key_of(&rel.to_string_lossy()).ok())
        .map_or(name, |key| format!("`[[{key}]]`"))
}

/// The number a parsed frontmatter block carries under `key`, accepting a number or a string:
/// a hand-written or previously-quoted value is honoured rather than read as absent, because
/// reading it as absent is exactly the id reissue the committed mark exists to prevent.
fn mark_in(fm: Option<&crate::librarian::frontmatter::Frontmatter>, key: &str) -> Option<u64> {
    fm.and_then(|f| f.extra.get(key)).and_then(|v| match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    })
}

/// The COMMITTED high-water mark `entry_high_water_<id_prefix>` in `doc`'s frontmatter, a number
/// or a numeric string. `None` when the document has no frontmatter, none that parses, or no
/// such key.
pub(crate) fn frontmatter_mark(doc: &str, id_prefix: &str) -> Option<u64> {
    let (fm, _) = crate::librarian::frontmatter::parse(doc).ok()?;
    mark_in(fm.as_ref(), &entry_high_water_key(id_prefix))
}

/// The bytes [`write_entry_into_ledger`] writes for entry `<id_prefix>-<num>` into the document
/// whose text is `doc` and whose label is `label`: pure, no lock, no file access. Both allocators
/// build their one file write with it (the derived arm writes it with no catalog lock held).
///
/// * `write_mark`: sets the committed mark to `max(frontmatter_mark, num)` with
///   `upsert_int_line`. A document with no frontmatter block is refused.
/// * `section`: spliced at the ledger's own heading level (`2` only as a declared default).
pub(crate) fn entry_text(
    doc: &str,
    label: &str,
    id_prefix: &str,
    num: u64,
    section: Option<&PendingSection>,
    write_mark: bool,
    caller: &str,
) -> Result<String> {
    let (fm, body) = match crate::librarian::frontmatter::parse(doc) {
        Ok(parsed) => parsed,
        Err(e) if write_mark => {
            return Err(LibrarianRecoverableError::new(format!("{caller}: {e}")));
        }
        Err(_) => (None, doc),
    };
    let mut text = if write_mark {
        // The mark is written into the SAME string the section is spliced into, so one file
        // write carries both: a caller that wrote the section afterwards would read-modify-write
        // the file a second time outside the transaction and could clobber a peer's committed
        // mark, walking the counter backwards.
        let hw_key = entry_high_water_key(id_prefix);
        let mark = mark_in(fm.as_ref(), &hw_key).map_or(num, |m| m.max(num));
        crate::librarian::frontmatter::upsert_int_line(doc, &hw_key, mark).ok_or_else(|| {
            LibrarianRecoverableError::with_hint(
                format!("{caller}: {label} has no frontmatter block to record `{hw_key}` in"),
                "A ledger's high-water mark is COMMITTED state, so the file needs a \
                 frontmatter block to hold it. Add a `---` frontmatter block at the top of \
                 the file; the mark is written there."
                    .to_string(),
            )
        })?
    } else {
        doc.to_string()
    };
    if let Some(s) = section {
        // The ledger's own heading level when it has one, `2` only as a declared default.
        let level = body_entry_heading_level(body, id_prefix).unwrap_or(2);
        text = splice_pending_section(&text, &format!("{id_prefix}-{num}"), level, s, caller)?;
    }
    Ok(text)
}

/// The refusal of an entry write whose `write_catalogued_file` of `path` failed with `e`: the
/// document by `label` and the error without its path. Both allocators give it.
pub(crate) fn entry_write_failed(
    e: anyhow::Error,
    path: &std::path::Path,
    label: &str,
    write_mark: bool,
    caller: &str,
) -> anyhow::Error {
    // The refusal and the io error write `path.display()` into their text.
    let e = without_path(&format!("{e:#}"), path, label);
    LibrarianRecoverableError::new(if write_mark {
        format!(
            "{caller}: cannot record the high-water mark in {label}: {e:#} — no id was \
             allocated"
        )
    } else {
        format!("{caller}: cannot write the section into {label}: {e:#} — no id was allocated")
    })
}

/// A section's text with its server-stamped validity line and the blank lines around it
/// dropped, so a section the server wrote compares equal to the body the caller passed.
///
/// `splice_pending_section` stamps `**Valid:** dated <today>` above a body that declares no
/// class, so the stamp is the one difference between the two that a retry on another day
/// changes. Any leading `**Valid:** dated YYYY-MM-DD` line is dropped, including one the caller
/// wrote, so two bodies that differ only in a caller-declared date compare equal. A leading
/// validity line of any other class is kept and compared.
fn without_validity_stamp(text: &str) -> &str {
    let text = text.trim();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let is_stamp = first
        .trim_end()
        .strip_prefix("**Valid:** dated ")
        .is_some_and(|date| {
            let b = date.as_bytes();
            b.len() == 10
                && b.iter().enumerate().all(|(i, c)| {
                    if i == 4 || i == 7 {
                        *c == b'-'
                    } else {
                        c.is_ascii_digit()
                    }
                })
        });
    if is_stamp {
        rest.trim()
    } else {
        text
    }
}

/// The number `N` of an entry heading line `<#…> <id_prefix>-N — <title>` whose title is
/// `title`; `None` for any other heading.
fn heading_number(heading_line: &str, id_prefix: &str, title: &str) -> Option<u64> {
    let text = heading_line.trim().trim_start_matches('#');
    // At least one `#`, then a space: a bare `F-1 — x` line is not a heading.
    if text.len() == heading_line.trim().len() || !text.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = text
        .trim_start()
        .strip_prefix(id_prefix)?
        .strip_prefix('-')?;
    let digits_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (digits, after) = rest.split_at(digits_end);
    let n: u64 = digits.parse().ok()?;
    // `F-01` is a different token from `F-1`; only the spelling the server writes is ours.
    if n.to_string() != digits {
        return None;
    }
    let after_title = after.trim_start().strip_prefix('—')?;
    (after_title.trim() == title.trim()).then_some(n)
}

/// The lowest `N` for which `doc` holds a section headed `<#…> <id_prefix>-N — <title>` whose
/// text after the heading equals `section_body` (both trimmed, a leading
/// `**Valid:** dated YYYY-MM-DD` line dropped from each) and which `is_recorded(N)` says the
/// catalog has not recorded. Pure.
///
/// This is how a retry finds the section its failed predecessor already wrote: the failed call
/// persisted no id, so the section on disk is an orphan, and writing a second one under the next
/// id is the duplicate the retry exists to avoid. The key is the heading's title and the body
/// text, with no marker in the committed file (ruling C1-R3), so two entries that are identical
/// in both become one, and on another machine an identical committed entry is adopted because
/// "recorded" is machine-local.
///
/// **What is NOT adopted** (a retry then writes a duplicate section under a new id):
/// - a heading spelled with `-` or `–` instead of `—`: `def_re` (`link_scan/extract.rs`) accepts
///   all three dashes, this match only the em dash the server writes;
/// - a caller body that itself contains a heading at or above the entry's level, because the
///   section on disk ends at that heading, so its text no longer equals the body;
/// - an `anchor_heading` deeper than the entry's level, because the heading the section was
///   inserted before then falls inside the section's text.
pub(crate) fn find_unrecorded_section(
    doc: &str,
    id_prefix: &str,
    title: &str,
    section_body: &str,
    is_recorded: &dyn Fn(u64) -> bool,
) -> Option<u64> {
    let wanted = without_validity_stamp(section_body);
    crate::librarian::tools::link_scan::extract::entry_sections(doc)
        .into_iter()
        .filter_map(|s| {
            let (heading, rest) = s.text.split_once('\n').unwrap_or((s.text.as_str(), ""));
            let n = heading_number(heading, id_prefix, title)?;
            (without_validity_stamp(rest) == wanted && !is_recorded(n)).then_some(n)
        })
        .min()
}

/// What became of the bytes (a section and/or the high-water mark) that were already on disk
/// when the catalog `COMMIT` failed.
#[derive(Debug)]
pub(crate) enum SectionRollback {
    /// The bytes this call wrote were still there, and the file is back to its pre-call
    /// state.
    Restored,
    /// The file no longer holds what this call wrote — another writer has touched it
    /// since, so putting the old bytes back would discard their edit. Left as found.
    ForeignChange,
    /// The rollback itself failed; the written bytes may still be on disk.
    Failed(std::io::Error),
}

/// Put `path` back to `original`, but ONLY if it still holds exactly `written`.
///
/// **The comparison is the point, not a nicety.** Between the write and this call
/// the file is protected by nothing — the `IMMEDIATE` transaction locks the catalog, never
/// the markdown — and a peer session editing the same ledger is the ordinary case on a
/// shared checkout. An unconditional restore would silently discard their edit in order to
/// repair ours, turning a recoverable failure into someone else's data loss.
pub(crate) fn restore_section_after_failed_commit(
    path: &std::path::Path,
    original: &str,
    written: &str,
) -> SectionRollback {
    // Through the read door with no roots: the bytes are compared with what this same call just
    // wrote, never returned (see the write below for why the roots are empty).
    match crate::librarian::read_door::ReadDoor::new(Vec::new()).text_for_write(path) {
        // The write that put `written` there was guarded; the check is repeated because the
        // file is protected by nothing between the two (see the comment above), and a link
        // planted in that window cannot be written through: the probe in the door fails its open
        // with ELOOP, or the replace swaps the link for a regular file.
        Ok(current) if current == written => {
            match crate::librarian::util::write_catalogued_file(
                // Empty on purpose: this restores a path the SAME call just wrote through the door
                // (leaf and containment already passed), so the only thing left to defend is a link
                // planted in between, which the leaf rule, the probe in the door and the spelled-repo
                // fallback cover.
                &[],
                path,
                original,
            ) {
                Ok(()) => SectionRollback::Restored,
                Err(e) => SectionRollback::Failed(std::io::Error::other(format!("{e:#}"))),
            }
        }
        Ok(_) => SectionRollback::ForeignChange,
        Err(e) => SectionRollback::Failed(std::io::Error::other(e.to_string())),
    }
}

/// `text` with the document's own path, and the directory it sits in, replaced by `label`.
///
/// A hint must name a document by its label and never by an absolute path, but the errors a
/// lower layer builds (the read door's `io_at`, `refused()`, `write_catalogued_file`'s refusal)
/// write `path.display()` into their text. Applied to every such error before it enters a hint.
/// A path the lower layer spells differently (a link's target, a canonical form) is not seen.
pub(crate) fn without_path(text: &str, path: &std::path::Path, label: &str) -> String {
    let mut out = text.replace(&path.display().to_string(), label);
    if let Some(dir) = path.parent().map(|d| d.display().to_string()) {
        if dir.len() > 1 {
            out = out.replace(&dir, label);
        }
    }
    out
}

/// `e` with `sentence` added to its message. A recoverable error stays recoverable and keeps its
/// hint.
pub(crate) fn with_sentence(e: anyhow::Error, sentence: &str) -> anyhow::Error {
    use crate::librarian::tools::LibrarianRecoverableError;
    match e.downcast_ref::<LibrarianRecoverableError>() {
        Some(lower) => anyhow::Error::new(LibrarianRecoverableError {
            message: format!("{}. {sentence}", lower.message.trim_end_matches('.')),
            hint: lower.hint.clone(),
            kind: lower.kind,
        }),
        None => anyhow::anyhow!("{}. {sentence}", format!("{e:#}").trim_end_matches('.')),
    }
}

/// How a tool names itself, what it failed to record and what it added to a document, in the
/// text of an error that follows a text twin whose catalog write failed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TwinWhat {
    /// The tool, as it opens its error text: `event_create`.
    pub caller: &'static str,
    /// What was not recorded: `event` in "so no event was recorded".
    pub recorded: &'static str,
    /// What the call added to the document: `section` in "the new section may still be in it".
    pub added: &'static str,
}

/// Bytes a call wrote into a document before its catalog `COMMIT`, with the bytes they replaced.
/// Kept so a failed catalog write can put the document back ([`TwinWrite::undo`]).
pub(crate) struct TwinWrite {
    pub path: std::path::PathBuf,
    pub original: String,
    pub written: String,
}

impl TwinWrite {
    /// The catalog write failed after this file write: put the file back if it still holds what
    /// this call wrote, and return an error that says what became of the file.
    pub(crate) fn undo(&self, what: &TwinWhat, cause: impl std::fmt::Display) -> anyhow::Error {
        let label = document_label(&self.path);
        // A keyed document's label is already backticked (`[[key]]`); a file name is not.
        let shown = if label.starts_with('`') {
            label.clone()
        } else {
            format!("`{label}`")
        };
        // Every lower-layer error that enters the text is stripped of the document's path first
        // (`without_path`): the catalog error, and the io error a failed restore carries.
        let cause = without_path(&cause.to_string(), &self.path, &label);
        let rollback =
            match restore_section_after_failed_commit(&self.path, &self.original, &self.written) {
                SectionRollback::Failed(io) => SectionRollback::Failed(std::io::Error::other(
                    without_path(&io.to_string(), &self.path, &label),
                )),
                other => other,
            };
        anyhow::anyhow!(
            "{}: the catalog write failed after {shown} was written, so no {} was recorded: \
             {cause}. {}",
            what.caller,
            what.recorded,
            twin_rollback_sentence(&rollback, what.added)
        )
    }
}

/// What a caller is told about the document after the catalog write failed: one sentence that
/// claims only what the rollback did. `added` names what the call put in the document.
pub(crate) fn twin_rollback_sentence(rollback: &SectionRollback, added: &str) -> String {
    match rollback {
        SectionRollback::Restored => "The document was put back as it was.".to_string(),
        SectionRollback::ForeignChange => format!(
            "The document was changed by another writer after this call wrote it, so it was \
             left as found and still holds the new {added}."
        ),
        SectionRollback::Failed(e) => {
            format!("Putting the document back failed ({e}); the new {added} may still be in it.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_label_is_the_grammar_form_or_the_file_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        assert_eq!(
            document_label(&dir.path().join("docs/ledger.md")),
            "`[[ledger]]`"
        );
        assert_eq!(
            document_label(&dir.path().join("docs/Bad_Name.md")),
            "Bad_Name.md"
        );
    }

    #[test]
    fn a_sentence_joins_a_recoverable_error_and_keeps_its_hint() {
        use crate::librarian::tools::LibrarianRecoverableError;
        const SENTENCE: &str = "Check the destination.";
        let e = with_sentence(
            LibrarianRecoverableError::with_hint("cannot write x.", "fix x"),
            SENTENCE,
        );
        let lower = e
            .downcast_ref::<LibrarianRecoverableError>()
            .expect("stays recoverable");
        assert_eq!(lower.message, format!("cannot write x. {SENTENCE}"));
        assert_eq!(lower.hint.as_deref(), Some("fix x"));
        let plain = with_sentence(anyhow::anyhow!("disk full"), SENTENCE);
        assert_eq!(format!("{plain:#}"), format!("disk full. {SENTENCE}"));
    }

    // mutation: return the absolute path.

    // ---- the failed-commit compensation, moved here with the code it tests -------------------

    /// The restore after a failed commit writes the pre-call bytes back, but only when the file
    /// still holds exactly what this call wrote. A link whose TARGET holds those bytes passes
    /// that comparison (`read_to_string` follows it), which is the case the guard exists for.
    #[cfg(unix)]
    #[test]
    fn restoring_a_section_never_writes_through_a_link() {
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.md");
        std::fs::write(&victim, "WRITTEN").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("ledger.md");
        std::os::unix::fs::symlink(&victim, &link).unwrap();

        let outcome = restore_section_after_failed_commit(&link, "ORIGINAL", "WRITTEN");

        assert!(
            matches!(outcome, SectionRollback::Failed(_)),
            "a link must not be written through: {outcome:?}"
        );
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "WRITTEN");
    }

    /// Control for the link test above: an ordinary file takes the same restore.
    #[test]
    fn restoring_a_section_still_restores_a_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.md");
        std::fs::write(&path, "WRITTEN").unwrap();

        let outcome = restore_section_after_failed_commit(&path, "ORIGINAL", "WRITTEN");

        assert!(matches!(outcome, SectionRollback::Restored), "{outcome:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "ORIGINAL");
    }

    /// The rollback is CONDITIONAL, and this is the condition. Nothing locks the markdown
    /// file between the section write and the rollback — the `IMMEDIATE` transaction locks
    /// the catalog, not the file — so a peer session editing the same ledger is the
    /// ordinary case here. An unconditional restore would repair our failed call by
    /// discarding their edit.
    #[test]
    fn a_file_changed_by_another_writer_is_left_alone_rather_than_restored() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("ledger.md");
        let peers_bytes = "a peer rewrote this file after our write\n";
        std::fs::write(&md, peers_bytes).unwrap();

        let outcome = restore_section_after_failed_commit(&md, "the original\n", "what we wrote\n");

        assert!(
            matches!(outcome, SectionRollback::ForeignChange),
            "a file that no longer holds our bytes must not be restored: {outcome:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&md).unwrap(),
            peers_bytes,
            "the peer's bytes must survive untouched"
        );
    }

    /// A rollback that could not run must say so rather than report the file clean. The
    /// caller's remedy differs between the two — "safe to retry" against "delete the
    /// section first" — so a failure reported as a restore is the duplicate-section bug
    /// with a reassuring message on top.
    #[test]
    fn an_unreadable_path_reports_failed_not_restored() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("never-created.md");

        let outcome =
            restore_section_after_failed_commit(&missing, "the original\n", "what we wrote\n");

        assert!(
            matches!(outcome, SectionRollback::Failed(_)),
            "an unreadable path cannot be restored and must not be reported clean: {outcome:?}"
        );
    }

    #[test]
    fn find_unrecorded_section_ignores_the_validity_stamp_and_skips_recorded_tokens() {
        let doc = "---\nentry_prefix: F\n---\n\n## F-4 — first\n\n**Valid:** dated 2026-01-01\n\nprose\n\n## Template for new entries\n";
        assert_eq!(
            find_unrecorded_section(doc, "F", "first", "prose", &|_| false),
            Some(4)
        );
        assert_eq!(
            find_unrecorded_section(doc, "F", "first", "prose", &|n| n == 4),
            None,
            "a token the catalog records is never adopted"
        );
        assert_eq!(
            find_unrecorded_section(doc, "F", "first", "other prose", &|_| false),
            None,
            "the same title over a different body is a different entry"
        );
        assert_eq!(
            find_unrecorded_section(doc, "F", "second", "prose", &|_| false),
            None,
            "the same body under a different title is a different entry"
        );
    }

    // mutation: compare titles only → the third assertion red.

    #[test]
    fn the_rollback_sentence_claims_only_what_happened() {
        let restored = twin_rollback_sentence(&SectionRollback::Restored, "section");
        assert!(restored.contains("put back as it was"), "{restored}");
        let foreign = twin_rollback_sentence(&SectionRollback::ForeignChange, "section");
        assert!(foreign.contains("left as found"), "{foreign}");
        assert!(foreign.contains("holds the new section"), "{foreign}");
        assert!(!foreign.contains("put back as it was"), "{foreign}");
        let failed = twin_rollback_sentence(
            &SectionRollback::Failed(std::io::Error::other("boom")),
            "relation line",
        );
        assert!(failed.contains("boom"), "{failed}");
        assert!(
            failed.contains("the new relation line may still be in it"),
            "the sentence names what the call added: {failed}"
        );
        assert!(!failed.contains("put back as it was"), "{failed}");
    }

    /// The error that follows a failed catalog write names the tool, what it did not record and
    /// what it added, from the caller's `TwinWhat`; nothing of the first caller is left in it.
    #[test]
    fn an_undo_error_speaks_for_its_own_caller() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("doc.md");
        std::fs::write(&path, "written\n").unwrap();
        let file = TwinWrite {
            path: path.clone(),
            original: "original\n".into(),
            written: "written\n".into(),
        };
        let what = TwinWhat {
            caller: "doc(link)",
            recorded: "link",
            added: "relation line",
        };
        let text = format!("{:#}", file.undo(&what, "disk full"));
        assert!(
            text.starts_with("doc(link): the catalog write failed after `doc.md` was written, so no link was recorded: disk full."),
            "{text}"
        );
        assert!(
            text.ends_with("The document was put back as it was."),
            "{text}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "original\n");
        assert!(!text.contains("event"), "{text}");
        assert!(!text.contains(&dir.path().display().to_string()), "{text}");
    }

    // mutation: render the write error without `without_path`.

    /// A keyed document is named once in the grammar form `` `[[key]]` ``; the label already
    /// carries its backticks, so the error must not wrap them a second time.
    #[test]
    fn an_undo_error_names_a_keyed_document_with_one_pair_of_backticks() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        let path = dir.path().join("docs/ledger.md");
        std::fs::write(&path, "written\n").unwrap();
        let file = TwinWrite {
            path,
            original: "original\n".into(),
            written: "written\n".into(),
        };
        let what = TwinWhat {
            caller: "doc(link)",
            recorded: "link",
            added: "relation line",
        };
        let text = format!("{:#}", file.undo(&what, "disk full"));
        assert!(
            text.starts_with("doc(link): the catalog write failed after `[[ledger]]` was written, so no link was recorded"),
            "{text}"
        );
        assert!(!text.contains("``[["), "{text}");
    }

    // mutation: wrap the label in backticks unconditionally in `undo`.
}
