//! Write-origin entry citations as `**Cites:**` lines inside the citing entry (D12 (3), E7a R4).
//!
//! A pure text step like [`links`](super::links). The old catalog holds an entry citation that a
//! tool call wrote (`entry_cite.origin = 'write'`) as a row. The derived index reads the same fact
//! from a relation line in the entry's span, so each row becomes one `**Cites:** [[<dst key>]]`
//! line at the end of the entry's own text, written with the code of a live `doc(link)` call: the
//! label `Cites` is the one `link_text::label_for_rel` gives the `cites` rel (a test pins it).

use crate::librarian::catalog::event_text::parse_event_sections_spanned;
use crate::librarian::cutover::entries::item;
use crate::librarian::cutover::plan::{Class, Item, Status};
use crate::librarian::derived::build::line_rels;
use crate::librarian::lifecycle::relations::rel_of_label;
use crate::librarian::tools::link_scan::extract::{entry_section_at, entry_sections};

pub const REASON_WRITTEN: &str = "cites line written";
pub const REASON_HELD: &str = "the entry already holds the line";
pub const REASON_NO_FORM: &str = "the destination has no name in the key space";
pub const REASON_NO_SECTION: &str = "the entry's section is not found in the text";
pub const REASON_AMBIGUOUS: &str = "the entry token is defined by more than one section";
pub const REASON_UNREADABLE: &str =
    "the line would not read back as a citation of the entry (an unclosed code fence before it?)";

/// The label every write cite is written under; the derived index reads it as the `cites` rel.
const LABEL: &str = "Cites";

/// `text` with one `**Cites:** <form>` line per write cite, and one item per cite.
///
/// A cite is `(src_local, form)`: the token of the citing entry and the grammar form of the cited
/// document, `None` when the grammar cannot name it. The line is the last line of the entry's own
/// text: the section that defines the token, up to the first section of a nested entry or of an
/// event, because a line there would belong to that entry or to that event, and an event's lines
/// carry no relation. A line goes after the lines the entry holds, one blank line before it.
/// Cites go in `(src_local, form)` order, whatever the order of the input; the same pair twice is
/// one line. A cite is:
/// - `already_exported` when the identical line is already in the entry's text;
/// - `unrecoverable` when its destination has no form, when the text does not define the token or
///   defines it more than once, or when the line would not read back as a `cites` relation inside
///   the entry; the text then stays as it was;
/// - `moved` otherwise.
pub fn export_write_cites(
    rel_path: &str,
    text: &str,
    cites: &[(String, Option<String>)],
) -> (String, Vec<Item>) {
    let mut text = text.to_owned();
    let mut items = Vec::new();
    let mut sorted: Vec<&(String, Option<String>)> = cites.iter().collect();
    sorted.sort();
    for (local, form) in sorted {
        let report = |status, reason: &str| {
            item(
                rel_path,
                Class::WriteCite,
                status,
                reason,
                Some(local.clone()),
            )
        };
        let Some(form) = form else {
            items.push(report(Status::Unrecoverable, REASON_NO_FORM));
            continue;
        };
        match splice_cite(&text, local, form) {
            Ok(Some(next)) => {
                text = next;
                items.push(report(Status::Moved, REASON_WRITTEN));
            }
            Ok(None) => items.push(report(Status::AlreadyExported, REASON_HELD)),
            Err(reason) => items.push(report(Status::Unrecoverable, reason)),
        }
    }
    (text, items)
}

/// One `unrecoverable` item per write cite of a document the plan cannot edit (`reason` is why).
pub fn refuse_write_cites(
    rel_path: &str,
    cites: &[(String, Option<String>)],
    reason: &str,
) -> Vec<Item> {
    let mut sorted: Vec<&(String, Option<String>)> = cites.iter().collect();
    sorted.sort();
    sorted
        .into_iter()
        .map(|(local, _)| {
            item(
                rel_path,
                Class::WriteCite,
                Status::Unrecoverable,
                reason,
                Some(local.clone()),
            )
        })
        .collect()
}

/// `text` with the line `**Cites:** <form>` as the last line of the own text of the entry
/// `local`; `Ok(None)` when the entry already holds that line.
fn splice_cite(text: &str, local: &str, form: &str) -> Result<Option<String>, &'static str> {
    let line = format!("**{LABEL}:** {form}");
    let sections = entry_sections(text);
    let mut defining = sections.iter().filter(|s| s.id == local);
    let section = defining.next().ok_or(REASON_NO_SECTION)?;
    if defining.next().is_some() {
        return Err(REASON_AMBIGUOUS);
    }
    // The entry's own text ends where a nested entry or an event section begins.
    let nested = sections
        .iter()
        .map(|s| s.heading_line)
        .chain(
            parse_event_sections_spanned(text)
                .into_iter()
                .map(|(_, span)| span.heading_line),
        )
        .filter(|&heading| heading > section.heading_line && heading <= section.end_line)
        .min();
    let own_end = nested.map_or(section.end_line, |heading| heading - 1);

    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let own = &lines[section.heading_line as usize - 1..(own_end as usize).min(lines.len())];
    if own.iter().any(|l| l.trim_end_matches(['\r', '\n']) == line) {
        return Ok(None);
    }
    let last = own
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .ok_or(REASON_NO_SECTION)?;
    let at = section.heading_line as usize - 1 + last;
    let eol = if lines[at].ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = String::with_capacity(text.len() + line.len() + 2 * eol.len());
    for (ix, held) in lines.iter().enumerate() {
        out.push_str(held);
        if ix == at {
            if !held.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(eol);
            out.push_str(&line);
            out.push_str(eol);
        }
    }
    // The new line is the third line after the last text line of the entry.
    let new_line = u32::try_from(at + 3).map_err(|_| REASON_UNREADABLE)?;
    let reads_back = line_rels(&out)
        .get(&new_line)
        .is_some_and(|rel| *rel == rel_of_label(LABEL))
        && entry_section_at(&entry_sections(&out), new_line).is_some_and(|s| s.id == local);
    reads_back.then_some(Some(out)).ok_or(REASON_UNREADABLE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::link_text::label_for_rel;

    const REL: &str = "docs/ledger.md";

    fn cite(local: &str, form: Option<&str>) -> (String, Option<String>) {
        (local.to_owned(), form.map(str::to_owned))
    }

    fn only(items: &[Item]) -> &Item {
        assert_eq!(items.len(), 1, "{items:?}");
        &items[0]
    }

    const TWO: &str = "# L\n\n## R-1 \u{2014} one\n\nbody\n\n## R-2 \u{2014} two\n\nbody2\n";

    #[test]
    fn the_label_is_one_the_code_reads_as_the_cites_rel() {
        assert_eq!(label_for_rel("cites").as_deref(), Ok(LABEL));
        assert_eq!(rel_of_label(LABEL), "cites");
    }

    #[test]
    fn a_write_cite_becomes_a_cites_line_at_the_end_of_its_entry() {
        let (out, items) = export_write_cites(REL, TWO, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(
            out,
            "# L\n\n## R-1 \u{2014} one\n\nbody\n\n**Cites:** [[t]]\n\n## R-2 \u{2014} two\n\nbody2\n"
        );
        let item = only(&items);
        assert_eq!(item.class, Class::WriteCite);
        assert_eq!(item.status, Status::Moved, "{item:?}");
        assert_eq!(item.path.as_deref(), Some(REL));
        assert_eq!(item.detail.as_deref(), Some("R-1"));
    }

    #[test]
    fn the_last_entry_of_a_text_without_a_final_newline_takes_the_line() {
        let (out, items) = export_write_cites(
            REL,
            "# L\n\n## R-1 \u{2014} one\n\nbody",
            &[cite("R-1", Some("[[t]]"))],
        );
        assert_eq!(
            out,
            "# L\n\n## R-1 \u{2014} one\n\nbody\n\n**Cites:** [[t]]\n"
        );
        assert_eq!(only(&items).status, Status::Moved);
    }

    #[test]
    fn two_cites_from_one_entry_are_two_lines_in_a_fixed_order() {
        let a = cite("R-1", Some("[[b]]"));
        let b = cite("R-1", Some("[[a]]"));
        let (forward, _) = export_write_cites(REL, TWO, &[a.clone(), b.clone()]);
        let (backward, items) = export_write_cites(REL, TWO, &[b, a]);
        assert_eq!(forward, backward);
        assert_eq!(
            forward,
            "# L\n\n## R-1 \u{2014} one\n\nbody\n\n**Cites:** [[a]]\n\n**Cites:** [[b]]\n\n## R-2 \u{2014} two\n\nbody2\n"
        );
        assert!(items.iter().all(|i| i.status == Status::Moved), "{items:?}");
    }

    #[test]
    fn the_same_cite_twice_is_one_line() {
        let twice = [cite("R-1", Some("[[t]]")), cite("R-1", Some("[[t]]"))];
        let (out, items) = export_write_cites(REL, TWO, &twice);
        assert_eq!(out.matches("**Cites:** [[t]]").count(), 1, "{out}");
        let statuses: Vec<Status> = items.iter().map(|i| i.status).collect();
        assert_eq!(statuses, [Status::Moved, Status::AlreadyExported]);
    }

    /// A parent's cite is not held by an identical line that sits in a nested entry's text: the
    /// line belongs to the child, so the parent gets its own.
    #[test]
    fn a_cite_line_in_a_nested_entry_is_not_held_by_the_parent() {
        let text = "# L\n\n## R-1 \u{2014} parent\n\nbody\n\n### R-2 \u{2014} child\n\nbody2\n\n**Cites:** [[t]]\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(only(&items).status, Status::Moved, "{items:?}");
        assert_eq!(
            out,
            "# L\n\n## R-1 \u{2014} parent\n\nbody\n\n**Cites:** [[t]]\n\n### R-2 \u{2014} child\n\nbody2\n\n**Cites:** [[t]]\n"
        );
        // The child's own cite is held by its own line.
        let (_, items) = export_write_cites(REL, text, &[cite("R-2", Some("[[t]]"))]);
        assert_eq!(only(&items).status, Status::AlreadyExported, "{items:?}");
    }

    #[test]
    fn a_cite_whose_line_the_entry_holds_is_already_exported() {
        let (once, _) = export_write_cites(REL, TWO, &[cite("R-1", Some("[[t]]"))]);
        let (twice, items) = export_write_cites(REL, &once, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(twice, once);
        let item = only(&items);
        assert_eq!(item.status, Status::AlreadyExported, "{item:?}");
        assert_eq!(item.class, Class::WriteCite);
    }

    #[test]
    fn the_line_of_another_entry_does_not_make_a_cite_exported() {
        let text =
            "# L\n\n## R-1 \u{2014} one\n\nbody\n\n## R-2 \u{2014} two\n\n**Cites:** [[t]]\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(only(&items).status, Status::Moved);
        assert!(out.contains("body\n\n**Cites:** [[t]]\n\n## R-2"), "{out}");
    }

    #[test]
    fn an_entry_that_holds_a_cites_paragraph_gets_a_separate_line_after_it() {
        let text = "# L\n\n## R-1 \u{2014} one\n\nbody\n\n**Cites:** [[x]]\n  wrapped\n\n## R-2 \u{2014} two\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(
            out,
            "# L\n\n## R-1 \u{2014} one\n\nbody\n\n**Cites:** [[x]]\n  wrapped\n\n**Cites:** [[t]]\n\n## R-2 \u{2014} two\n"
        );
        assert_eq!(only(&items).status, Status::Moved);
    }

    #[test]
    fn a_cite_of_an_entry_the_text_does_not_define_is_unrecoverable() {
        let (out, items) = export_write_cites(REL, TWO, &[cite("R-9", Some("[[t]]"))]);
        assert_eq!(out, TWO);
        let item = only(&items);
        assert_eq!(item.status, Status::Unrecoverable);
        assert_eq!(item.reason, REASON_NO_SECTION);
        assert!(!item.reason.contains('/'), "no path: {}", item.reason);
    }

    #[test]
    fn a_token_two_sections_define_is_unrecoverable() {
        let text = "# L\n\n## R-1 \u{2014} one\n\n## R-1 \u{2014} again\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(out, text);
        assert_eq!(only(&items).reason, REASON_AMBIGUOUS);
    }

    #[test]
    fn a_cite_whose_destination_has_no_form_is_unrecoverable() {
        let (out, items) = export_write_cites(REL, TWO, &[cite("R-1", None)]);
        assert_eq!(out, TWO);
        let item = only(&items);
        assert_eq!(item.status, Status::Unrecoverable);
        assert_eq!(item.reason, REASON_NO_FORM);
    }

    #[test]
    fn a_cite_the_text_cannot_hold_is_unrecoverable_and_leaves_the_text() {
        let text = "# L\n\n## R-1 \u{2014} one\n\n```\nnever closed\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(out, text);
        let item = only(&items);
        assert_eq!(item.status, Status::Unrecoverable);
        assert_eq!(item.reason, REASON_UNREADABLE);
    }

    #[test]
    fn a_parent_entry_takes_the_line_before_its_nested_entry() {
        let text =
            "# L\n\n## R-1 \u{2014} parent\n\nbody\n\n### R-2 \u{2014} child\n\nchild body\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(
            out,
            "# L\n\n## R-1 \u{2014} parent\n\nbody\n\n**Cites:** [[t]]\n\n### R-2 \u{2014} child\n\nchild body\n"
        );
        assert_eq!(only(&items).status, Status::Moved);
        // The child's own cite goes to the end of the child.
        let (out, _) = export_write_cites(REL, text, &[cite("R-2", Some("[[t]]"))]);
        assert!(out.ends_with("child body\n\n**Cites:** [[t]]\n"), "{out}");
    }

    #[test]
    fn an_entry_that_holds_an_event_section_takes_the_line_before_it() {
        use crate::librarian::catalog::event_text::{splice_event, EventText};
        let event = EventText {
            id: "n-1".to_owned(),
            kind: "note".to_owned(),
            created_at_ms: 1,
            author: None,
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: Vec::new(),
            payload: serde_json::json!({ "text": "hello" }),
        };
        let base = "# L\n\n## R-1 \u{2014} one\n\nbody\n";
        // The event section sits inside the entry: its `###` heading is deeper than the entry's.
        let spliced = splice_event(base, &event).unwrap();
        let event_text = &spliced[spliced.find("### note").expect("the event heading")..];
        let text = format!("{base}\n{event_text}");
        assert!(
            entry_sections(&text)[0].end_line as usize >= text.lines().count(),
            "the event section lies in the entry's span:\n{text}"
        );
        let (out, items) = export_write_cites(REL, &text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(only(&items).status, Status::Moved, "{items:?}\n{text}");
        let cites = out.find("**Cites:** [[t]]").unwrap();
        let events = out.find("<!-- event").unwrap();
        assert!(cites < events, "{out}");
        // The line is the entry's, not the event's: a second pass finds it.
        let (again, items) = export_write_cites(REL, &out, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(again, out);
        assert_eq!(only(&items).status, Status::AlreadyExported);
    }

    #[test]
    fn a_crlf_text_keeps_crlf() {
        let text = "# L\r\n\r\n## R-1 \u{2014} one\r\n\r\nbody\r\n";
        let (out, items) = export_write_cites(REL, text, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(
            out,
            "# L\r\n\r\n## R-1 \u{2014} one\r\n\r\nbody\r\n\r\n**Cites:** [[t]]\r\n"
        );
        assert_eq!(only(&items).status, Status::Moved);
        let (again, _) = export_write_cites(REL, &out, &[cite("R-1", Some("[[t]]"))]);
        assert_eq!(again, out);
    }

    #[test]
    fn refused_cites_are_one_unrecoverable_item_each() {
        let items = refuse_write_cites(
            REL,
            &[cite("R-2", Some("[[t]]")), cite("R-1", None)],
            "document not in HEAD",
        );
        let got: Vec<(&str, Status)> = items
            .iter()
            .map(|i| (i.detail.as_deref().unwrap(), i.status))
            .collect();
        assert_eq!(
            got,
            [
                ("R-1", Status::Unrecoverable),
                ("R-2", Status::Unrecoverable)
            ]
        );
        assert!(items.iter().all(|i| i.class == Class::WriteCite));
    }
}
