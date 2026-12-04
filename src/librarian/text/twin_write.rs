//! The text of an entry write: the bytes an entry write puts in the committed markdown, the label
//! that names a document in output, and the refusal texts. The functions read and write no
//! database.
//!
//! `append_entry` (`append_entry_derived`) builds its one file write with [`entry_text`].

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

/// The bytes an entry write puts in the document whose text is `doc` and whose label is `label`
/// for entry `<id_prefix>-<num>`: pure, no lock, no file access. `append_entry` builds its one
/// file write with it.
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
/// document by `label` and the error without its path. `append_entry` gives it.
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

/// The bytes a call wrote into the document at `path`: the document's whole text as written.
pub(crate) struct TwinWrite {
    pub path: std::path::PathBuf,
    pub written: String,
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

    /// The ledger of the `entry_text` tests: a declared prefix and an anchor, no mark yet.
    const LEDGER: &str = "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n\n\
                          ## Template for new entries\n\nboilerplate\n";

    fn pending(title: &str, anchor: &str) -> PendingSection {
        PendingSection {
            title: title.to_string(),
            body: "prose".to_string(),
            anchor_heading: anchor.to_string(),
            index_row: None,
        }
    }

    /// One string carries the mark and the section, so one file write lands both.
    #[test]
    fn entry_text_carries_the_mark_and_the_section() {
        let section = pending("first", "## Template for new entries");
        let text = entry_text(LEDGER, "l", "F", 1, Some(&section), true, "test").unwrap();
        assert!(text.contains("entry_high_water_F: 1"), "{text}");
        assert_eq!(text.matches("## F-1 — first").count(), 1, "{text}");
    }

    /// The committed mark is `max(mark, num)`: an entry numbered below the mark leaves it.
    #[test]
    fn entry_text_never_moves_the_mark_down() {
        let doc = "---\nkind: tracker\nentry_prefix: F\nentry_high_water_F: 9\n---\n\n# Ledger\n\n\
                   ## Template for new entries\n\nboilerplate\n";
        let section = pending("first", "## Template for new entries");
        let text = entry_text(doc, "l", "F", 4, Some(&section), true, "test").unwrap();
        assert!(text.contains("entry_high_water_F: 9"), "{text}");
        assert!(!text.contains("entry_high_water_F: 4"), "{text}");
    }
    // mutation: write `num` instead of `max(mark, num)`.

    /// Without `write_mark` the frontmatter is left byte-identical, and a file with no
    /// frontmatter block still takes the section.
    #[test]
    fn entry_text_without_the_mark_leaves_the_frontmatter_alone() {
        let bare = "# Q\n\n## Template\n";
        let text = entry_text(
            bare,
            "l",
            "F",
            1,
            Some(&pending("first", "## Template")),
            false,
            "test",
        )
        .expect("a file without frontmatter takes a section when no mark is asked for");
        assert!(text.contains("## F-1 — first"), "{text}");
        assert!(!text.contains("entry_high_water"), "{text}");

        let section = pending("first", "## Template for new entries");
        let text = entry_text(LEDGER, "l", "F", 1, Some(&section), false, "test").unwrap();
        assert!(
            text.starts_with("---\nkind: tracker\nentry_prefix: F\n---\n"),
            "{text}"
        );
        assert!(!text.contains("entry_high_water"), "{text}");
    }
    // mutation: ignore `write_mark`.

    /// A committed mark needs a frontmatter block to live in: a file without one is refused, and
    /// the hint names the fix.
    #[test]
    fn entry_text_refuses_the_mark_in_a_file_without_frontmatter() {
        let err = entry_text(
            "# Q\n\n## Template\n",
            "l",
            "F",
            1,
            Some(&pending("first", "## Template")),
            true,
            "test",
        )
        .expect_err("a committed mark needs a frontmatter block to live in");
        let hint = err
            .downcast_ref::<LibrarianRecoverableError>()
            .expect("must be the librarian RecoverableError, so this routes isError:false")
            .hint
            .clone()
            .unwrap_or_default();
        assert!(hint.contains("frontmatter block"), "the hint names the fix");
    }

    /// The section takes the ledger's own heading level: entries headed `###` get a `###` section,
    /// formatted `<level> <ID> — <title>` (link_scan's `def_re`), before the anchor and with the
    /// mark advanced in the same string. A hard-coded `##` is the U-40 defect.
    #[test]
    fn entry_text_writes_the_section_at_the_ledgers_own_heading_level() {
        let doc =
            "---\nkind: tracker\nentry_prefix: U\n---\n\n# Ledger\n\n### U-38 — first\n\nbody\n\n\
                   ## Template for new entries\n\nboilerplate\n";
        let section = PendingSection {
            title: "server wrote this".to_string(),
            body: "the prose".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        let text = entry_text(doc, "l", "U", 39, Some(&section), true, "test").unwrap();
        assert!(
            text.contains("### U-39 — server wrote this\n"),
            "the section at the ledger's own level: {text}"
        );
        assert!(!text.contains("\n## U-39"), "{text}");
        assert!(
            text.find("### U-39").unwrap() < text.find("## Template for new entries").unwrap(),
            "inserted before the anchor: {text}"
        );
        assert!(
            text.contains("the prose\n\n## Template for new entries"),
            "one blank line before the anchor: {text}"
        );
        assert!(text.contains("entry_high_water_U: 39"), "{text}");
    }
    // mutation: `body_entry_heading_level(..).unwrap_or(2)` -> `2` -> `## U-39`.

    /// A body with trailing blank lines is trimmed before it is written: the section still ends
    /// with exactly one blank line before the anchor.
    #[test]
    fn entry_text_trims_the_bodys_trailing_blank_lines() {
        let section = PendingSection {
            title: "trailing whitespace".to_string(),
            body: "the prose\n\n\n".to_string(),
            anchor_heading: "## Template for new entries".to_string(),
            index_row: None,
        };
        let text = entry_text(LEDGER, "l", "F", 1, Some(&section), true, "test").unwrap();
        assert!(
            text.contains("the prose\n\n## Template for new entries"),
            "exactly one blank line before the anchor: {text}"
        );
    }
    // mutation: strip one `\n` instead of `trim_end()` in `render_pending_section` -> red.

    /// The refusal of a failed ledger write names the document by its label, not by its path, and
    /// still says why: here a ledger that is a symbolic link out of its directory.
    #[cfg(unix)]
    #[test]
    fn a_write_refusal_names_the_document_by_label_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.md");
        std::fs::write(&victim, LEDGER).unwrap();
        let md = dir.path().join("ledger.md");
        std::os::unix::fs::symlink(&victim, &md).unwrap();

        let e = crate::librarian::util::write_catalogued_file(&[], &md, "new\n")
            .expect_err("a write through a symbolic link is refused");
        let text = format!(
            "{:#}",
            entry_write_failed(e, &md, "`[[ledger]]`", true, "test")
        );

        assert!(text.contains("symbolic link"), "says why: {text}");
        assert!(text.contains("`[[ledger]]`"), "names the label: {text}");
        let link_dir = dir.path().to_string_lossy().into_owned();
        assert!(!text.contains(&link_dir), "no absolute path: {text}");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), LEDGER);

        // An io error of the lower layer spells the document's path: the label replaces it.
        let io = anyhow::anyhow!("open {}: permission denied", md.display());
        let text = format!(
            "{:#}",
            entry_write_failed(io, &md, "`[[ledger]]`", true, "test")
        );
        assert!(text.contains("permission denied"), "says why: {text}");
        assert!(!text.contains(&link_dir), "no absolute path: {text}");
    }
    // mutation: drop the `without_path` call in `entry_write_failed` -> the directory shows.

    // mutation: compare titles only → the third assertion red.
}
