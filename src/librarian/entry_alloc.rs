//! The entry-id allocator of a ledger (E6b-R9, O-2).
//!
//! An entry id is `<prefix>-N`, and `N` is one past the largest of the inputs that record which
//! ids the ledger has issued ([`next_id`]). Each input can understate (compaction moves entries out
//! of the body; a clone or a move loses a machine's reservation table) and none overstates, so the
//! largest wins and no id is issued twice. [`allocate`] takes the body (headings and index rows)
//! and the committed frontmatter mark, both in the ledger's file, so the file alone numbers the
//! entry; no machine-local table is read.
//!
//! [`allocate`] is pure: it reads the text it is given, writes nothing and takes no lock.

use anyhow::Result;

use crate::librarian::text::entry_section::{
    body_claimed_indices, body_entry_heading_level, declared_prefixes_from_frontmatter,
    refuse_undeclared_prefix, PendingSection,
};
use crate::librarian::text::twin_write::{find_unrecorded_section, frontmatter_mark};
use crate::librarian::tools::LibrarianRecoverableError;

/// One past the largest of `maxima` that are present, and at least 1: the next id under a prefix
/// whose issued ids each input bounds from below.
pub(crate) fn next_id(maxima: &[Option<u64>]) -> u64 {
    maxima.iter().flatten().map(|m| m + 1).fold(1, u64::max)
}

/// What [`allocate`] assigned, and the inputs it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Allocation {
    /// The number of the entry: `<prefix>-<n>`.
    pub n: u64,
    /// The largest index the body line-anchors (a heading or an index-table row), if any.
    pub body_max: Option<u64>,
    /// The committed mark `entry_high_water_<prefix>` the frontmatter carries, if any.
    pub frontmatter_max: Option<u64>,
    /// The heading level the ledger's existing entries use, when it heads any (an observation,
    /// never the default a written section takes).
    pub heading_level: Option<usize>,
    /// `n` is that of a section already in the file identical to the call's: nothing is to be
    /// written.
    pub adopted: bool,
}

/// Allocate the next id under `id_prefix` from the ledger text `doc` alone.
///
/// The prefix must be one the frontmatter declares (`entry_prefix`), else the call is refused with
/// the texts of [`refuse_undeclared_prefix`]: `label` names the ledger as output may
/// name it, `address` is the `id` the hint's `doc(update)` call reaches it by. With a `section` (as
/// rendered, its `**Cites:**` line included), the lowest-numbered section of the file whose title
/// and body equal it is adopted ([`find_unrecorded_section`] with nothing counted as recorded,
/// O-2): a retry after a lost response finds its own section, and two deliberate identical appends
/// become one entry. Otherwise `n` is [`next_id`] over the body's largest index and the mark.
pub(crate) fn allocate(
    doc: &str,
    label: &str,
    address: &str,
    id_prefix: &str,
    section: Option<&PendingSection>,
) -> Result<Allocation> {
    let (fm, body) = crate::librarian::frontmatter::parse(doc)
        .map_err(|e| LibrarianRecoverableError::new(format!("allocate_entry_id: {e}")))?;
    let declared = declared_prefixes_from_frontmatter(fm.as_ref());
    if !declared.iter().any(|d| d == id_prefix) {
        return Err(refuse_undeclared_prefix(
            label, id_prefix, &declared, address,
        ));
    }
    let body_max = body_claimed_indices(body, id_prefix).last().copied();
    let frontmatter_max = frontmatter_mark(doc, id_prefix);
    let adopted_n = section
        .and_then(|s| find_unrecorded_section(doc, id_prefix, &s.title, &s.body, &|_| false));
    Ok(Allocation {
        n: adopted_n.unwrap_or_else(|| next_id(&[body_max, frontmatter_max])),
        body_max,
        frontmatter_max,
        heading_level: body_entry_heading_level(body, id_prefix),
        adopted: adopted_n.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ledger declaring `F` and `W`, with `mark` as its `F` mark when given, and `body`.
    fn ledger(mark: Option<u64>, body: &str) -> String {
        let mark = mark.map_or(String::new(), |m| format!("entry_high_water_F: {m}\n"));
        format!(
            "---\nkind: tracker\ntitle: Log\nentry_prefix: [F, W]\n{mark}---\n\n# Log\n\n{body}"
        )
    }

    fn section(title: &str, body: &str) -> PendingSection {
        PendingSection {
            title: title.into(),
            body: body.into(),
            anchor_heading: "## Archive".into(),
            index_row: None,
        }
    }

    fn alloc(doc: &str, section: Option<&PendingSection>) -> Allocation {
        allocate(doc, "`[[log]]`", "log", "F", section).unwrap()
    }

    #[test]
    fn next_id_is_one_past_the_largest_input_and_at_least_one() {
        assert_eq!(next_id(&[]), 1);
        assert_eq!(next_id(&[None, None]), 1);
        assert_eq!(next_id(&[Some(0)]), 1);
        assert_eq!(next_id(&[Some(4), None, Some(9), Some(2)]), 10);
        assert_eq!(next_id(&[None, Some(7)]), 8);
        // The old allocator's rule, over every arrangement of three small inputs.
        let values = [None, Some(0), Some(1), Some(5)];
        for a in values {
            for b in values {
                for c in values {
                    let old = a
                        .map_or(0, |m| m + 1)
                        .max(b.map_or(0, |m| m + 1))
                        .max(c.map_or(0, |m| m + 1))
                        .max(1);
                    assert_eq!(next_id(&[a, b, c]), old, "{a:?} {b:?} {c:?}");
                }
            }
        }
    }

    #[test]
    fn allocate_takes_the_max_of_body_index_rows_and_mark_plus_one() {
        let body = "| ID | t |\n|----|---|\n| F-5 | five |\n\n## F-2 — two\n\ntext\n\n## Archive\n";
        let got = alloc(&ledger(Some(3), body), None);
        assert_eq!(
            got,
            Allocation {
                n: 6,
                body_max: Some(5),
                frontmatter_max: Some(3),
                heading_level: Some(2),
                adopted: false,
            }
        );
        // The mark leads: it decides.
        let got = alloc(&ledger(Some(9), body), None);
        assert_eq!(
            (got.n, got.body_max, got.frontmatter_max),
            (10, Some(5), Some(9))
        );
        // Nothing issued yet.
        let got = alloc(&ledger(None, "## Archive\n"), None);
        assert_eq!(
            (got.n, got.body_max, got.frontmatter_max, got.heading_level),
            (1, None, None, None)
        );
    }

    #[test]
    fn index_rows_count_as_claimed_ids() {
        let body = "| ID | t |\n|----|---|\n| F-4 | four |\n| `F-3` | three |\n\n## Archive\n";
        let got = alloc(&ledger(None, body), None);
        assert_eq!((got.n, got.body_max), (5, Some(4)));
        assert_eq!(got.heading_level, None, "a row heads nothing");
        // A prose mention claims nothing.
        let got = alloc(&ledger(None, "Planned: F-99 later.\n\n## Archive\n"), None);
        assert_eq!((got.n, got.body_max), (1, None));
    }

    /// The twin of `allocate_entry_id_never_reissues_an_id_the_archive_still_defines`: a body
    /// compacted to an archive companion claims nothing, and the committed mark alone carries the
    /// history.
    #[test]
    fn allocate_never_reissues_an_id_the_mark_still_holds() {
        let got = alloc(&ledger(Some(7), "Entries archived.\n\n## Archive\n"), None);
        assert_eq!(
            (got.n, got.body_max, got.frontmatter_max),
            (8, None, Some(7))
        );
    }

    /// A ledger hosting two namespaces keeps their counters apart: the `F` mark and `F` entries
    /// never number a `W` entry. Ported from the old catalog allocator's
    /// `allocate_entry_id_keeps_prefixes_independent`.
    #[test]
    fn allocate_keeps_prefixes_independent() {
        let doc = ledger(Some(3), "## F-5 — five\n\nx\n\n## Archive\n");
        assert_eq!(alloc(&doc, None).n, 6);
        let w = allocate(&doc, "`[[log]]`", "log", "W", None).unwrap();
        assert_eq!(
            (w.n, w.body_max, w.frontmatter_max),
            (1, None, None),
            "a second prefix must start at 1, not inherit F's mark or body"
        );
    }
    // mutation: read the mark of `F` whatever `id_prefix` is -> W-4.

    /// A fresh copy of the shipped session-log template allocates `F-1` and `W-1`: its frontmatter
    /// declares both, and its example index rows (`| F-<n> |`) claim no id. A digit-shaped example
    /// row made every fresh log start at `F-2`/`W-2`.
    /// docs/issues/archive/2026-08-21-session-log-template-example-row-burns-id.md
    #[test]
    fn a_fresh_session_log_template_allocates_f1_and_w1() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/templates/session-log.md");
        let template = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        for prefix in ["F", "W"] {
            let got = allocate(&template, "`[[log]]`", "log", prefix, None)
                .unwrap_or_else(|e| panic!("a fresh template must allocate {prefix}: {e:#}"));
            assert_eq!(
                got.n, 1,
                "a fresh copy of the template must not pre-burn {prefix}-1: {got:?}"
            );
        }
    }
    // mutation: turn the template's `| F-<n> |` example row into `| F-1 |` -> F-2.

    #[test]
    fn the_declaration_refusals_are_the_old_allocators_texts() {
        let refusal = |doc: &str, prefix: &str| {
            let e = allocate(doc, "`[[log]]`", "log", prefix, None).unwrap_err();
            let e = e
                .downcast::<LibrarianRecoverableError>()
                .expect("a recoverable refusal");
            (e.message, e.hint.unwrap_or_default())
        };

        let (msg, hint) = refusal("---\nkind: tracker\n---\n\n# Log\n", "F");
        assert_eq!(
            msg,
            "allocate_entry_id: `[[log]]` does not declare an entry_prefix"
        );
        assert!(
            hint.contains(
                "doc(action=\"update\", id=\"log\", patch={extra: {\"entry_prefix\": \"F\"}})"
            ),
            "the hint addresses the ledger by `address`: {hint}"
        );

        let (msg, hint) = refusal(&ledger(None, ""), "R");
        assert_eq!(msg, "allocate_entry_id: `R` is not declared by this ledger");
        assert_eq!(
            hint,
            "`[[log]]` declares `entry_prefix: F, W` — pass one of those, or add `R` to the list."
        );

        // The old allocator gives the same two texts through the same builder.
        for declared in [vec![], vec!["F".to_string(), "W".to_string()]] {
            let ours = refuse_undeclared_prefix("`[[log]]`", "R", &declared, "log").to_string();
            let doc = if declared.is_empty() {
                "---\nkind: tracker\n---\n\n# Log\n".to_string()
            } else {
                ledger(None, "")
            };
            let (msg, hint) = refusal(&doc, "R");
            assert_eq!(ours, format!("{msg} (hint: {hint})"));
        }
    }

    /// O-2: a retry whose first response was lost finds its own section and mark in the file, and
    /// adopts the section's number instead of writing a second one.
    #[test]
    fn a_retry_after_a_lost_response_adopts_the_section_it_finds() {
        let body = "## F-3 — Lost\n\n**Valid:** dated 2026-01-02\n\nWhat happened.\n\n\
                    **Cites:** [[conventions]]\n\n## Archive\n";
        let doc = ledger(Some(3), body);
        let retry = section("Lost", "What happened.\n\n**Cites:** [[conventions]]");
        let got = alloc(&doc, Some(&retry));
        assert_eq!(
            got,
            Allocation {
                n: 3,
                body_max: Some(3),
                frontmatter_max: Some(3),
                heading_level: Some(2),
                adopted: true,
            }
        );
        // Another title, body or cite line is a new entry.
        for other in [
            section("Found", "What happened.\n\n**Cites:** [[conventions]]"),
            section("Lost", "Something else.\n\n**Cites:** [[conventions]]"),
            section("Lost", "What happened.\n\n**Cites:** [[architecture]]"),
            section("Lost", "What happened."),
        ] {
            let got = alloc(&doc, Some(&other));
            assert_eq!((got.n, got.adopted), (4, false), "{other:?}");
        }
    }

    /// O-2: the lowest-numbered identical section is adopted, however old: two deliberate identical
    /// appends become one entry.
    #[test]
    fn an_older_identical_section_is_adopted() {
        let body = "## F-1 — Same\n\nSame body.\n\n## F-2 — Other\n\nOther.\n\n\
                    ## F-4 — Same\n\nSame body.\n\n## Archive\n";
        let got = alloc(&ledger(Some(4), body), Some(&section("Same", "Same body.")));
        assert_eq!((got.n, got.adopted), (1, true));
    }
}
