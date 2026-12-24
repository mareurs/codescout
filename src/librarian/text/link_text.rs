//! A manual link as committed markdown: one relation line under the source document's
//! `## Relations` heading, such as `**Supersedes:** [[dst-key]]`.
//!
//! The catalog keeps a link as an `artifact_link` row. Plan C2 writes the same fact into the
//! document it starts from, so Plan D can export old rows into this format and Plan E can stop
//! reading the rows. This module builds the label, splices the line and does no I/O. A label is
//! read back from text by [`crate::librarian::lifecycle::relations::relations`]; the derived
//! index stores none.

use crate::librarian::identity::grammar::{extract_spanned, Reference};
use crate::librarian::lifecycle::relations::{rel_of_label, relation_labels, relations};
use crate::librarian::text::event_text::{
    home_lines, parse_event_sections_spanned, splice_under_home,
};
use crate::markdown::frontmatter;
use crate::util::markdown_fence::FenceState;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::ops::Range;

/// The heading that is the home of every relation line of a document.
pub(crate) const RELATIONS_HEADING: &str = "## Relations";

/// The relation label for a link `rel`: its words (split on `_`, `-` and space) in lowercase,
/// joined with spaces, the first letter a capital. `depends_on` gives `Depends on`.
///
/// The error says why `rel` gives no label. A label is what `lifecycle::relations` reads: ASCII
/// letters and single spaces, at least two characters, the last one lowercase.
pub(crate) fn label_for_rel(rel: &str) -> Result<String, String> {
    let words: Vec<String> = rel
        .split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut label = words.join(" ");
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    valid_label(&label).map(|()| label)
}
/// Whether a link of `rel` is a `supersedes` link: any spelling the label reader takes as
/// `Supersedes` (`supersedes`, `SUPERSEDES`, `Supersedes`) writes the destination's `status:
/// superseded` and the row's canonical rel. One predicate for the whole write
/// (`tools::link_derived::call`): the destination's status, the row's rel and the document the
/// answer names, so they never disagree on which file changed.
pub(crate) fn is_superseding(rel: &str) -> bool {
    label_for_rel(rel).is_ok_and(|label| rel_of_label(&label) == "supersedes")
}

/// `doc` with the line `**<label>:** <form>` added to its `## Relations` section, in text order:
/// before the first declaring line (a column-0 `**Label:**` line outside a code fence) whose text is
/// greater than the new line's, with one blank line after it; with no greater line, at the end of
/// the section after one blank line. The heading is created at the end of the body when absent.
/// `Ok(None)` when the identical line is already in that section (a repeated link adds nothing).
///
/// The text order makes a line that two branches add to the same document merge as one line, and
/// keeps a document's relation lines in one order whatever order the links were made in. Text is
/// compared with a trailing `\r` removed; a line put before a CRLF line ends in CRLF.
///
/// `form` is one grammar token such as `[[key]]` or `[[key:F-3]]`, without whitespace. It is an
/// error when `form` is not such a token, when the frontmatter does not parse, or when the new line
/// would not be read back as a relation of `label` (for example an unclosed code fence before the
/// insertion point swallows it): the check re-reads the result with `lifecycle::relations`.
pub(crate) fn splice_relation(doc: &str, label: &str, form: &str) -> Result<Option<String>> {
    if let Err(why) = valid_label(label) {
        bail!(
            "`{label}` is not a relation label: {why}",
            label = label.escape_debug()
        );
    }
    if !(form.starts_with("[[") && form.ends_with("]]") && !form.contains(char::is_whitespace)) {
        bail!(
            "relation target {:?} is not one [[…]] token without whitespace",
            form
        );
    }
    let (_, body) = frontmatter::parse(doc)?;
    let line = format!("**{label}:** {form}");
    if home_lines(body, RELATIONS_HEADING)
        .iter()
        .any(|l| l.trim_end_matches('\r') == line)
    {
        return Ok(None);
    }
    let out = match first_greater_line(body, &line) {
        Some((at, eol)) => {
            let new_body = format!("{}{line}{eol}{eol}{}", &body[..at], &body[at..]);
            frontmatter::replace_body(doc, &new_body).unwrap_or(new_body)
        }
        None => splice_under_home(doc, body, RELATIONS_HEADING, &format!("{line}\n")),
    };
    // An open code fence, or other text that swallows the new line, would make the relation
    // invisible to the reader, and a repeat of the call would then add it again.
    if readable_copies(&out, label, &line) != readable_copies(doc, label, &line) + 1 {
        bail!(
            "the relation line `{line}` would not be readable back from this document (an \
             unclosed code fence before the insertion point is the usual cause); nothing was added"
        );
    }
    Ok(Some(out))
}

/// `doc` with the relation `(label, form)` removed from its body (outside code fences and `## Events`
/// sections), preserving the frontmatter block byte for byte.
///
/// - Matches relation paragraphs using [`relation_labels`] and [`rel_of_label`] (case-insensitively),
///   including hard-wrapped continuation lines (`**Rests on:** [[a]]\n  [[b]]`).
/// - Returns `Ok(None)` when no matching relation citation exists (idempotent).
/// - Cleans surrounding punctuation (such as `**Depends on:** [[a]], [[b]].`).
/// - When the declaring line's sole target is removed while continuation lines survive, promotes
///   the first surviving continuation line onto the `**<Label>:**` line so remaining targets stay
///   attached to the relation paragraph.
/// - When all targets in the paragraph are removed, deletes the paragraph; if that empties
///   `## Relations`, removes the empty `## Relations` heading as well.
pub(crate) fn remove_relation(doc: &str, label: &str, form: &str) -> Result<Option<String>> {
    if let Err(why) = valid_label(label) {
        bail!(
            "`{label}` is not a relation label: {why}",
            label = label.escape_debug()
        );
    }
    if !(form.starts_with("[[") && form.ends_with("]]") && !form.contains(char::is_whitespace)) {
        bail!(
            "relation target {:?} is not one [[…]] token without whitespace",
            form
        );
    }
    let wanted_rel = rel_of_label(label);
    let wanted_target = form[2..form.len() - 2].trim();

    let (_, body) = frontmatter::parse(doc)?;
    let fm_byte_len = doc.len() - body.len();
    let line_offset = frontmatter::body_line_offset(doc, body);
    let event_spans = parse_event_sections_spanned(doc);
    let para_labels = relation_labels(doc);

    #[derive(Clone)]
    struct WikiSpan {
        doc_range: Range<usize>,
        matches_target: bool,
    }

    let mut spans_by_doc_line: BTreeMap<u32, Vec<WikiSpan>> = BTreeMap::new();
    for sc in extract_spanned(doc) {
        if matches!(sc.citation.reference, Reference::Bare { .. }) {
            continue;
        }
        let raw_slice = doc.get(sc.range.clone()).unwrap_or("");
        let matches_target = raw_slice == form
            || match &sc.citation.reference {
                Reference::File { repo: None, key } => key.as_str() == wanted_target,
                Reference::File {
                    repo: Some(repo),
                    key,
                } => format!("{}/{}", repo.as_str(), key.as_str()) == wanted_target,
                Reference::Entry {
                    repo: None,
                    key,
                    token,
                } => format!("{}:{token}", key.as_str()) == wanted_target,
                Reference::Entry {
                    repo: Some(repo),
                    key,
                    token,
                } => format!("{}/{}:{token}", repo.as_str(), key.as_str()) == wanted_target,
                Reference::Malformed { raw } => raw.trim() == wanted_target,
                Reference::Bare { .. } => false,
            };
        spans_by_doc_line
            .entry(sc.citation.line)
            .or_default()
            .push(WikiSpan {
                doc_range: sc.range,
                matches_target,
            });
    }

    #[derive(Clone)]
    struct RawLine {
        doc_line: u32,
        doc_byte_start: usize,
        raw: String,
        fenced: bool,
        in_event: bool,
    }

    let mut fence = FenceState::new();
    let mut cursor = fm_byte_len;
    let mut lines: Vec<RawLine> = body
        .split_inclusive('\n')
        .enumerate()
        .map(|(ix, raw)| {
            let doc_byte_start = cursor;
            cursor += raw.len();
            let trimmed = raw.strip_suffix('\n').unwrap_or(raw).trim_end_matches('\r');
            let delimiter = fence.feed(trimmed.trim_start());
            let fenced = delimiter || fence.in_fence();
            let doc_line = (line_offset + ix + 1) as u32;
            let in_event = event_spans
                .iter()
                .any(|(_, span)| (span.heading_line..=span.end_line).contains(&doc_line));
            RawLine {
                doc_line,
                doc_byte_start,
                raw: raw.to_owned(),
                fenced,
                in_event,
            }
        })
        .collect();

    fn line_eol(s: &str) -> &'static str {
        if s.ends_with("\r\n") {
            "\r\n"
        } else if s.ends_with('\n') {
            "\n"
        } else {
            ""
        }
    }

    fn bold_header_end(text: &str) -> Option<usize> {
        let rest = text.strip_prefix("**")?;
        let close = rest.find(":**")?;
        Some(2 + close + 3)
    }

    let mut changed = false;
    let mut keep = vec![true; lines.len()];
    let mut ix = 0;
    while ix < lines.len() {
        if lines[ix].in_event {
            ix += 1;
            continue;
        }
        let Some(para_lbl) = para_labels.get(&lines[ix].doc_line) else {
            ix += 1;
            continue;
        };
        let text0 = lines[ix].raw.trim_end_matches(['\r', '\n']);
        let Some(hdr_end) = bold_header_end(text0) else {
            ix += 1;
            continue;
        };
        // Find extent `ix..p_end` of this declaring line's paragraph.
        let mut p_end = ix + 1;
        while p_end < lines.len() {
            if lines[p_end].in_event || !para_labels.contains_key(&lines[p_end].doc_line) {
                break;
            }
            let t = lines[p_end].raw.trim_end_matches(['\r', '\n']);
            if bold_header_end(t).is_some() {
                break;
            }
            p_end += 1;
        }

        if rel_of_label(para_lbl) != wanted_rel {
            ix = p_end;
            continue;
        }

        let any_match = (ix..p_end).any(|k| {
            spans_by_doc_line
                .get(&lines[k].doc_line)
                .is_some_and(|v| v.iter().any(|ws| ws.matches_target))
        });
        if !any_match {
            ix = p_end;
            continue;
        }

        changed = true;
        let hdr_prefix = text0[..hdr_end].to_owned();

        // Compute post-removal `(indent_prefix, cleaned_content, was_modified)` for each line `k` in `ix..p_end`.
        let mut line_results: Vec<(String, String, bool)> = Vec::with_capacity(p_end - ix);
        for (offset_k, line_k) in lines[ix..p_end].iter().enumerate() {
            let k = ix + offset_k;
            let text_k = line_k.raw.trim_end_matches(['\r', '\n']);
            let content_start = if k == ix {
                let after_hdr = &text_k[hdr_end..];
                let ws = after_hdr.len() - after_hdr.trim_start_matches([' ', '\t']).len();
                hdr_end + ws
            } else {
                text_k.len() - text_k.trim_start_matches([' ', '\t']).len()
            };
            let indent = if k == ix {
                String::new()
            } else {
                text_k[..content_start].to_owned()
            };
            let seg = &text_k[content_start..];
            let seg_doc_start = line_k.doc_byte_start + content_start;
            let seg_doc_end = line_k.doc_byte_start + text_k.len();

            let empty_spans = Vec::new();
            let line_spans = spans_by_doc_line
                .get(&line_k.doc_line)
                .unwrap_or(&empty_spans);
            let mut remove_ranges: Vec<Range<usize>> = Vec::new();
            let mut surviving_cites = 0usize;
            for ws in line_spans {
                if ws.doc_range.start >= seg_doc_start && ws.doc_range.end <= seg_doc_end {
                    if ws.matches_target {
                        remove_ranges.push(
                            (ws.doc_range.start - seg_doc_start)
                                ..(ws.doc_range.end - seg_doc_start),
                        );
                    } else {
                        surviving_cites += 1;
                    }
                }
            }
            if remove_ranges.is_empty() {
                line_results.push((indent, seg.to_owned(), false));
            } else {
                let cleaned = remove_spans_from_segment(seg, &remove_ranges, surviving_cites > 0);
                line_results.push((indent, cleaned, true));
            }
        }

        let all_empty = line_results.iter().all(|(_, seg, _)| seg.is_empty());
        if all_empty {
            for flag in &mut keep[ix..p_end] {
                *flag = false;
            }
            // Drop one adjacent blank separator line so removal does not leave doubled blank lines.
            if p_end < keep.len()
                && keep[p_end]
                && lines[p_end].raw.trim_end_matches(['\r', '\n']).is_empty()
            {
                keep[p_end] = false;
            } else if ix > 0
                && keep[ix - 1]
                && lines[ix - 1].raw.trim_end_matches(['\r', '\n']).is_empty()
            {
                keep[ix - 1] = false;
            }
        } else if !line_results[0].1.is_empty() {
            if line_results[0].2 {
                let eol0 = line_eol(&lines[ix].raw);
                lines[ix].raw = format!("{hdr_prefix} {}{eol0}", line_results[0].1);
            }
            for (rel_k, (indent, seg, modified)) in line_results.into_iter().enumerate().skip(1) {
                let k = ix + rel_k;
                if seg.is_empty() {
                    keep[k] = false;
                } else if modified {
                    let eol_k = line_eol(&lines[k].raw);
                    lines[k].raw = format!("{indent}{seg}{eol_k}");
                }
            }
        } else {
            // Line `ix` lost its sole target while at least one continuation line survived:
            // promote the first surviving continuation line onto `**<Label>:**` so it is never orphaned!
            let first_surv = line_results
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, (_, seg, _))| !seg.is_empty())
                .map(|(idx, _)| idx)
                .expect("checked !all_empty");
            let eol0 = line_eol(&lines[ix].raw);
            lines[ix].raw = format!("{hdr_prefix} {}{eol0}", line_results[first_surv].1);
            keep[ix + first_surv] = false;
            for (rel_k, (indent, seg, modified)) in line_results.into_iter().enumerate().skip(1) {
                if rel_k == first_surv {
                    continue;
                }
                let k = ix + rel_k;
                if seg.is_empty() {
                    keep[k] = false;
                } else if modified {
                    let eol_k = line_eol(&lines[k].raw);
                    lines[k].raw = format!("{indent}{seg}{eol_k}");
                }
            }
        }

        ix = p_end;
    }

    if !changed {
        return Ok(None);
    }

    let mut surviving: Vec<RawLine> = lines
        .into_iter()
        .zip(keep)
        .filter_map(|(l, k)| k.then_some(l))
        .collect();

    // If `## Relations` now holds only blank lines up to the next heading of level <= 2 (or EOF),
    // drop the emptied `## Relations` section cleanly.
    fn heading_level(rl: &RawLine) -> Option<(usize, &str)> {
        if rl.fenced {
            return None;
        }
        let t = rl.raw.trim_end_matches(['\r', '\n']).trim_start();
        let level = t.bytes().take_while(|b| *b == b'#').count();
        if level == 0 || level > 6 || t.as_bytes().get(level) != Some(&b' ') {
            return None;
        }
        Some((level, t[level + 1..].trim()))
    }

    if let Some(h_ix) = surviving
        .iter()
        .position(|rl| heading_level(rl) == Some((2, "Relations")))
    {
        let sec_end = surviving[h_ix + 1..]
            .iter()
            .position(|rl| matches!(heading_level(rl), Some((lvl, _)) if lvl <= 2))
            .map_or(surviving.len(), |p| h_ix + 1 + p);
        let section_is_blank = surviving[h_ix + 1..sec_end]
            .iter()
            .all(|rl| rl.raw.trim_end_matches(['\r', '\n']).trim().is_empty());
        if section_is_blank {
            let mut drop_start = h_ix;
            if sec_end == surviving.len() {
                while drop_start > 0
                    && surviving[drop_start - 1]
                        .raw
                        .trim_end_matches(['\r', '\n'])
                        .is_empty()
                {
                    drop_start -= 1;
                }
            }
            surviving.drain(drop_start..sec_end);
        }
    }

    let mut new_body: String = surviving.into_iter().map(|rl| rl.raw).collect();
    if line_offset > 0
        && !new_body.is_empty()
        && body.starts_with('\n')
        && !new_body.starts_with(['\n', '\r'])
    {
        let eol = if body.starts_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        new_body.insert_str(0, eol);
    }
    let out = frontmatter::replace_body(doc, &new_body).unwrap_or(new_body);
    Ok(Some(out))
}

/// Remove `ranges` (sorted, non-overlapping byte ranges within `seg`) from a relation line's
/// content segment, cleaning adjacent list separators (`,`, `;`, whitespace) and returning `""`
/// when no citations survive and only whitespace/list punctuation remains.
fn remove_spans_from_segment(
    seg: &str,
    ranges: &[Range<usize>],
    has_surviving_cites: bool,
) -> String {
    let mut buf = seg.to_owned();
    for r in ranges.iter().rev() {
        let before = &buf[..r.start];
        let after = &buf[r.end..];
        if before.trim_matches([' ', '\t']).is_empty() {
            let mut rest = after.trim_start_matches([' ', '\t']);
            if let Some(stripped) = rest.strip_prefix([',', ';']) {
                rest = stripped.trim_start_matches([' ', '\t']);
            }
            buf = rest.to_owned();
        } else {
            let mut left = before.trim_end_matches([' ', '\t']);
            if let Some(stripped) = left.strip_suffix([',', ';']) {
                left = stripped.trim_end_matches([' ', '\t']);
            }
            let right = after.trim_start_matches([' ', '\t']);
            if right.is_empty() || right.starts_with([',', ';', '.', ')', ']']) {
                buf = format!("{left}{right}");
            } else {
                buf = format!("{left} {right}");
            }
        }
    }
    let trimmed = buf.trim_matches([' ', '\t']);
    if !has_surviving_cites
        && trimmed
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, ',' | ';' | '.'))
    {
        String::new()
    } else {
        trimmed.to_owned()
    }
}

/// Where in `body` the relation line `line` goes by text order: the byte offset of the first
/// declaring line of the `## Relations` section, outside a code fence, whose text (trailing `\r`
/// removed) is greater than `line`, and the line ending to use there (`\r\n` when that line ends in
/// `\r`). `None` when no declaring line is greater: the line goes at the end of the section.
///
/// A declaring line is one the relation reader labels: `relation_labels` of the line alone is not
/// empty. The line ends the paragraph before it (a bold field does), so the paragraph above keeps
/// its labels whether it ends in a blank line or in a wrapped line.
fn first_greater_line(body: &str, line: &str) -> Option<(usize, &'static str)> {
    home_lines(body, RELATIONS_HEADING)
        .into_iter()
        .find(|l| {
            let text = l.trim_end_matches('\r');
            text > line && !relation_labels(text).is_empty()
        })
        .and_then(|l| {
            // `home_lines` yields slices of `body`, so a line's offset is its distance from `body`.
            // The check is defensive: a slice that did not lie in `body` (a change to `home_lines`)
            // gives no place, and the line goes at the end of the section as it always did.
            let at = (l.as_ptr() as usize).checked_sub(body.as_ptr() as usize)?;
            body.get(at..)?.starts_with(l).then_some(())?;
            Some((at, if l.ends_with('\r') { "\r\n" } else { "\n" }))
        })
}

/// Whether `label` is one the reader takes: ASCII letters and spaces, a capital first, a
/// lowercase letter last, so at least two characters. This restates the pattern of
/// `lifecycle::relations::label_of`; `splice_relation` re-reads its result, so a drift between
/// the two shows as a refusal and never as a line that reads back as nothing.
fn valid_label(label: &str) -> Result<(), String> {
    let first = label.chars().next();
    let last = label.chars().last();
    if !label.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') {
        return Err("a rel may hold only letters, and `_`, `-` and space between words (a digit or another character gives no label)".to_string());
    }
    if label.len() < 2
        || !first.is_some_and(|c| c.is_ascii_uppercase())
        || !last.is_some_and(|c| c.is_ascii_lowercase())
    {
        return Err(
            "a label needs two letters or more, a capital first and a lowercase letter last"
                .to_string(),
        );
    }
    Ok(())
}

/// How many lines of `doc` are exactly `line` and are read as a relation of `label`.
fn readable_copies(doc: &str, label: &str, line: &str) -> usize {
    let read: std::collections::HashSet<u32> = relations(doc)
        .into_iter()
        .filter(|r| r.label == label)
        .map(|r| r.line)
        .collect();
    doc.lines()
        .enumerate()
        .filter(|(ix, l)| *l == line && read.contains(&(*ix as u32 + 1)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::identity::grammar::parse_target;

    const DOC: &str = "---\ntitle: T\n---\n\n# T\n\nbody\n";

    fn count_of(doc: &str, needle: &str) -> usize {
        doc.matches(needle).count()
    }

    #[test]
    fn rel_words_become_a_label() {
        assert_eq!(label_for_rel("depends_on").unwrap(), "Depends on");
        assert_eq!(label_for_rel("see-also").unwrap(), "See also");
        assert_eq!(label_for_rel("implements").unwrap(), "Implements");
        assert_eq!(label_for_rel("supersedes").unwrap(), "Supersedes");
        assert_eq!(label_for_rel("Rests ON").unwrap(), "Rests on");
        assert_eq!(
            label_for_rel("__rests--on  ").unwrap(),
            "Rests on",
            "empty words are dropped"
        );
    }

    // mutation: `rel_of_label` keeps the case of the label's letters.
    #[test]
    fn every_spelling_of_one_label_has_one_canonical_rel() {
        use crate::librarian::lifecycle::relations::rel_of_label;
        for rel in ["depends_on", "depends-on", "Depends On", "__depends--on "] {
            let label = label_for_rel(rel).unwrap();
            assert_eq!(rel_of_label(&label), "depends_on", "{rel:?}");
        }
    }

    #[test]
    fn a_rel_with_a_digit_is_not_a_label() {
        let why = label_for_rel("depends2").unwrap_err();
        assert!(why.contains("letter"), "{why}");
    }

    #[test]
    fn a_rel_that_gives_no_valid_label_says_why() {
        for rel in ["", "_-_", "a", "dép", "see/also", "x\ny", "a:b"] {
            let why = label_for_rel(rel).expect_err(rel);
            assert!(!why.is_empty(), "{rel:?}");
            assert!(
                !why.contains('\n'),
                "the reason never echoes the rel's own line ends: {why:?}"
            );
        }
    }

    #[test]
    fn a_new_line_goes_under_one_relations_heading() {
        let once = splice_relation(DOC, "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        assert!(once.starts_with("---\ntitle: T\n---\n"), "{once}");
        assert!(
            once.ends_with("body\n\n## Relations\n\n**Implements:** [[dst]]\n"),
            "{once}"
        );
        let twice = splice_relation(&once, "Rests on", "[[other]]")
            .unwrap()
            .unwrap();
        assert_eq!(count_of(&twice, "## Relations"), 1, "{twice}");
        assert!(
            twice.ends_with("**Implements:** [[dst]]\n\n**Rests on:** [[other]]\n"),
            "{twice}"
        );
    }

    // mutation: always append.
    #[test]
    fn a_line_takes_its_sorted_place_and_leaves_the_next_heading_alone() {
        let doc = "# T\n\n## Relations\n\n**Rests on:** [[a]]\n\n## Later\n\ntext\n";
        let out = splice_relation(doc, "Implements", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "# T\n\n## Relations\n\n**Implements:** [[b]]\n\n**Rests on:** [[a]]\n\n## Later\n\ntext\n"
        );
    }
    // This one is green with always-append, and stays as a guard on the other side.
    // mutation: insert before the first declaring line whatever its text.
    #[test]
    fn a_line_that_sorts_last_still_appends() {
        let doc = "# T\n\n## Relations\n\n**Rests on:** [[a]]\n\n## Later\n\ntext\n";
        let out = splice_relation(doc, "Supersedes", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "# T\n\n## Relations\n\n**Rests on:** [[a]]\n\n**Supersedes:** [[b]]\n\n## Later\n\ntext\n"
        );
    }

    // mutation: the inserted line and its blank line end in `\n` whatever the greater line ends in.
    #[test]
    fn a_crlf_document_takes_the_line_before_the_greater_line_and_keeps_crlf() {
        let doc = "# T\r\n\r\n## Relations\r\n\r\n**Rests on:** [[a]]\r\n";
        let out = splice_relation(doc, "Implements", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "# T\r\n\r\n## Relations\r\n\r\n**Implements:** [[b]]\r\n\r\n**Rests on:** [[a]]\r\n"
        );
        assert_eq!(
            splice_relation(&out, "Implements", "[[b]]").unwrap(),
            None,
            "the CRLF copy is the same line"
        );
    }

    // mutation: the scan for the first greater line does not skip a fence's lines.
    #[test]
    fn a_greater_line_inside_a_fence_is_not_an_insertion_point() {
        let doc = "# T\n\n## Relations\n\n**Alpha link:** [[a]]\n\n```\n**Zzz:** [[z]]\n```\n\n**Rests on:** [[r]]\n";
        let out = splice_relation(doc, "Implements", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "# T\n\n## Relations\n\n**Alpha link:** [[a]]\n\n```\n**Zzz:** [[z]]\n```\n\n**Implements:** [[b]]\n\n**Rests on:** [[r]]\n",
            "the fenced `**Zzz:**` line is text, not a place"
        );
    }

    // The line before the insertion point is the last line of the previous paragraph, not a blank
    // line. The new line is a bold field, so the reader ends that paragraph at it: it gets its own
    // label and the previous paragraph keeps its own on every line, with no extra blank line.
    // mutation: insert before the continuation line, inside the previous paragraph.
    #[test]
    fn a_line_after_a_continuation_line_gets_its_own_label() {
        use crate::librarian::lifecycle::relations::relation_labels;
        let doc =
            "# T\n\n## Relations\n\n**Alpha link:** [[a]]\nwrapped [[w]]\n**Rests on:** [[r]]\n";
        let out = splice_relation(doc, "Implements", "[[b]]")
            .unwrap()
            .unwrap();
        let labels = relation_labels(&out);
        let got: Vec<(u32, &str)> = labels.iter().map(|(n, l)| (*n, l.as_str())).collect();
        assert_eq!(
            got,
            [
                (5, "Alpha link"),
                (6, "Alpha link"),
                (7, "Implements"),
                (9, "Rests on")
            ],
            "{out}"
        );
        let read = relations(&out);
        let implements: Vec<_> = read.iter().filter(|r| r.label == "Implements").collect();
        assert_eq!(implements.len(), 1, "{read:?}");
        assert_eq!(implements[0].reference, parse_target("b"));
        assert!(
            read.iter()
                .any(|r| r.label == "Alpha link" && r.reference == parse_target("w")),
            "the continuation line's citation stays the previous paragraph's: {read:?}"
        );
    }

    // mutation: append, which conflicts where the two branches both added the line.
    #[test]
    fn the_same_link_added_on_two_branches_merges_as_one_line() {
        use crate::librarian::derived::testkit::git;
        let base = "# T\n\n## Relations\n\n**Depends on:** [[a]]\n\n**Supersedes:** [[z]]\n";
        let ours = splice_relation(base, "Implements", "[[k]]")
            .unwrap()
            .unwrap();
        let ours = splice_relation(&ours, "Supersedes", "[[zz]]")
            .unwrap()
            .unwrap();
        let theirs = splice_relation(base, "Implements", "[[k]]")
            .unwrap()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("ours", ours.as_str()),
            ("base", base),
            ("theirs", theirs.as_str()),
        ] {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let merged = git(dir.path(), &["merge-file", "-p", "ours", "base", "theirs"]);
        assert_eq!(merged, ours, "the shared line merges as one line");
    }

    #[test]
    fn the_same_line_twice_is_a_no_op() {
        let once = splice_relation(DOC, "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            splice_relation(&once, "Implements", "[[dst]]").unwrap(),
            None
        );
        // The same target under another label is a new fact, and so is another target.
        assert!(splice_relation(&once, "Rests on", "[[dst]]")
            .unwrap()
            .is_some());
        assert!(splice_relation(&once, "Implements", "[[dst2]]")
            .unwrap()
            .is_some());
    }

    #[test]
    fn an_identical_line_outside_the_relations_section_does_not_count() {
        let doc =
            "# T\n\n**Implements:** [[dst]]\n\n```\n## Relations\n**Implements:** [[dst]]\n```\n";
        let out = splice_relation(doc, "Implements", "[[dst]]")
            .unwrap()
            .expect("a line elsewhere is not the idempotent copy");
        assert!(
            out.ends_with("```\n\n## Relations\n\n**Implements:** [[dst]]\n"),
            "{out}"
        );
    }

    #[test]
    fn a_crlf_copy_of_the_line_is_still_the_same_line() {
        let doc = "# T\r\n\r\n## Relations\r\n\r\n**Implements:** [[dst]]\r\n";
        assert_eq!(splice_relation(doc, "Implements", "[[dst]]").unwrap(), None);
    }

    #[test]
    fn lifecycle_relations_reads_the_written_line_back() {
        let out = splice_relation(DOC, "Depends on", "[[dst-key]]")
            .unwrap()
            .unwrap();
        let read = relations(&out);
        assert_eq!(read.len(), 1, "{read:?}");
        assert_eq!(read[0].label, "Depends on");
        assert_eq!(read[0].reference, parse_target("dst-key"));
        let entry = splice_relation(&out, "Supersedes", "[[dst-key:F-3]]")
            .unwrap()
            .unwrap();
        let read = relations(&entry);
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!(read[1].label, "Supersedes");
        assert_eq!(read[1].reference, parse_target("dst-key:F-3"));
    }

    /// One document holding both sections, written in turn: event, relation, event, relation. The
    /// second relation has the label `Mutates`, the same label as each event's own `**Mutates:**`
    /// line, and the second event mutates the same target, so the identical line stands once in
    /// each section. Each writer must keep its own heading single, put its text in its own section,
    /// and not take the other's line for its own: an idempotence check that looked outside
    /// `## Relations` would return `None` for the last splice, and an event splice that ended its
    /// section at the wrong heading would lose or misorder the second event.
    #[test]
    fn one_document_holds_events_and_relation_lines_in_turn() {
        use crate::librarian::text::event_text::{parse_event_sections, splice_event, EventText};
        let event = |id: &str, mutates: &str| EventText {
            id: id.to_owned(),
            kind: "note".to_owned(),
            created_at_ms: 1_794_637_800_000,
            author: Some("alice".to_owned()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: vec![mutates.to_owned()],
            payload: serde_json::json!({ "text": format!("text of {id}") }),
        };
        let mutates = label_for_rel("mutates").unwrap();
        assert_eq!(mutates, "Mutates");

        let doc = splice_event(DOC, &event("ev-1", "[[a]]")).unwrap();
        let doc = splice_relation(&doc, "Implements", "[[x]]")
            .unwrap()
            .unwrap();
        let doc = splice_event(&doc, &event("ev-2", "[[y]]")).unwrap();
        let doc = splice_relation(&doc, &mutates, "[[y]]")
            .unwrap()
            .expect("the event's identical line is not the idempotent copy");

        assert_eq!(count_of(&doc, "\n## Events\n"), 1, "{doc}");
        assert_eq!(count_of(&doc, "\n## Relations\n"), 1, "{doc}");
        let events = parse_event_sections(&doc);
        assert_eq!(
            events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["ev-1", "ev-2"],
            "{doc}"
        );
        assert_eq!(events[0].mutates, ["[[a]]"]);
        assert_eq!(events[1].mutates, ["[[y]]"]);

        // The reader takes every column-0 label line, so each event's `**Mutates:**` line is a
        // relation too, in document order before the `## Relations` lines.
        let read: Vec<(String, &str)> = relations(&doc)
            .into_iter()
            .map(|r| {
                (
                    r.label,
                    doc.lines().nth(r.line as usize - 1).unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("Mutates".to_owned(), "**Mutates:** [[a]]"),
                ("Mutates".to_owned(), "**Mutates:** [[y]]"),
                ("Implements".to_owned(), "**Implements:** [[x]]"),
                ("Mutates".to_owned(), "**Mutates:** [[y]]"),
            ],
            "{doc}"
        );
        let relations_at = doc.find("\n## Relations\n").unwrap();
        assert!(
            doc.find("\n## Events\n").unwrap() < relations_at,
            "the events section was written first and stays first: {doc}"
        );
        assert!(
            doc[relations_at..].ends_with("**Implements:** [[x]]\n\n**Mutates:** [[y]]\n"),
            "both relation lines sit in the relations section, in call order: {doc}"
        );
        // A repeat of the last link changes nothing, although the event holds the same line.
        assert_eq!(splice_relation(&doc, &mutates, "[[y]]").unwrap(), None);
    }

    #[test]
    fn the_frontmatter_block_stays_byte_for_byte() {
        let doc = "---\r\ntitle: T\r\ntags: [a]\r\n---\nbody\n";
        let out = splice_relation(doc, "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        assert!(
            out.starts_with("---\r\ntitle: T\r\ntags: [a]\r\n---\n"),
            "{out}"
        );
    }

    #[test]
    fn a_document_with_no_body_gets_the_heading_and_the_line() {
        let out = splice_relation("---\ntitle: T\n---\n", "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        assert_eq!(relations(&out).len(), 1, "{out}");
        let bare = splice_relation("", "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        assert_eq!(bare, "## Relations\n\n**Implements:** [[dst]]\n");
    }

    #[test]
    fn a_document_with_an_unclosed_fence_refuses_a_line_that_would_not_read_back() {
        let doc = "# T\n\n```\nunclosed\n";
        let err = splice_relation(doc, "Implements", "[[dst]]").unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("would not be readable back"), "{text}");
        assert!(text.contains("nothing was added"), "{text}");
    }

    #[test]
    fn a_form_that_could_forge_a_line_is_refused() {
        for form in ["[[a]]\n**Rests on:** [[b]]", "[[a]] [[b]]", "a", "[[a]", ""] {
            assert!(
                splice_relation(DOC, "Implements", form).is_err(),
                "{form:?} must be refused"
            );
        }
    }

    #[test]
    fn a_label_the_reader_would_not_take_is_refused() {
        // `lifecycle::relations` takes `^\*\*([A-Z][A-Za-z ]*[a-z]):\*\*`; a label that fails it
        // would leave a line that reads back as nothing.
        for label in ["x", "Depends2", "", "A\nB"] {
            assert!(
                splice_relation(DOC, label, "[[dst]]").is_err(),
                "{label:?} must be refused"
            );
        }
    }

    #[test]
    fn malformed_frontmatter_is_an_error_and_not_a_guess() {
        assert!(
            splice_relation("---\ntitle: [unclosed\n---\nbody\n", "Implements", "[[d]]").is_err()
        );
        assert!(
            remove_relation("---\ntitle: [unclosed\n---\nbody\n", "Implements", "[[d]]").is_err()
        );
    }

    #[test]
    fn remove_relation_is_idempotent_drops_empty_relations_heading_and_spares_events_and_fences() {
        let added = splice_relation(DOC, "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        let back = remove_relation(&added, "Implements", "[[dst]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            back, DOC,
            "removing sole relation restores original document"
        );
        assert_eq!(
            remove_relation(&back, "Implements", "[[dst]]").unwrap(),
            None,
            "second removal is a no-op"
        );

        // Two relations under `## Relations`, followed by another heading: removing one keeps the other,
        // removing the second drops `## Relations` cleanly without disturbing `## Later`.
        let base = "# T\n\n## Later\n\ntext\n";
        let doc = "# T\n\n## Relations\n\n**Implements:** [[b]]\n\n**Rests on:** [[a]]\n\n## Later\n\ntext\n";
        let one_left = remove_relation(doc, "Implements", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            one_left,
            "# T\n\n## Relations\n\n**Rests on:** [[a]]\n\n## Later\n\ntext\n"
        );
        let zero_left = remove_relation(&one_left, "Rests on", "[[a]]")
            .unwrap()
            .unwrap();
        assert_eq!(zero_left, base);

        // Multi-target line removes only the requested target; fenced and event lines stay untouched.
        use crate::librarian::text::event_text::{splice_event, EventText};
        let ev = EventText {
            id: "ev-1".to_owned(),
            kind: "note".to_owned(),
            created_at_ms: 1_794_637_800_000,
            author: Some("alice".to_owned()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: vec!["[[y]]".to_owned()],
            payload: serde_json::json!({ "text": "hello" }),
        };
        let with_ev_and_fence = format!(
            "{}\n```\n**Depends on:** [[a]]\n```\n\n## Relations\n\n**Depends on:** [[a]] [[b]]\n\n**Mutates:** [[y]]\n",
            splice_event(DOC, &ev).unwrap().trim_end()
        );
        let after_a = remove_relation(&with_ev_and_fence, "Depends on", "[[a]]")
            .unwrap()
            .unwrap();
        assert!(
            after_a.contains("```\n**Depends on:** [[a]]\n```"),
            "fenced line must remain untouched: {after_a}"
        );
        assert!(
            after_a.contains("## Relations\n\n**Depends on:** [[b]]\n"),
            "remaining token [[b]] stays on line: {after_a}"
        );
        let after_y = remove_relation(&after_a, "Mutates", "[[y]]")
            .unwrap()
            .unwrap();
        assert!(
            after_y.contains("<!-- event") && after_y.contains("**Mutates:** [[y]]"),
            "event's own **Mutates:** line must remain untouched: {after_y}"
        );
    }

    #[test]
    fn remove_relation_handles_punctuation_case_insensitive_labels_continuations_and_entry_tokens()
    {
        // 1. Comma/period punctuation + case-insensitive label (`**Depends On:**`).
        let punct = "---\ntitle: t\n---\n\n## Relations\n\n**Depends On:** [[a]], [[b]], [[c]].\n";
        let drop_first = remove_relation(punct, "Depends on", "[[a]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            drop_first,
            "---\ntitle: t\n---\n\n## Relations\n\n**Depends On:** [[b]], [[c]].\n"
        );
        let drop_mid = remove_relation(punct, "Depends on", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            drop_mid,
            "---\ntitle: t\n---\n\n## Relations\n\n**Depends On:** [[a]], [[c]].\n"
        );
        let drop_last = remove_relation(&drop_first, "Depends on", "[[c]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            drop_last,
            "---\ntitle: t\n---\n\n## Relations\n\n**Depends On:** [[b]].\n"
        );
        let drop_sole = remove_relation(&drop_last, "Depends on", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(drop_sole, "---\ntitle: t\n---\n");

        // 2. Hard-wrapped continuation lines: removing line 2 drops line 2; removing line 1's sole
        //    target promotes `[[b]]` onto `**Rests on:**` so `[[b]]` is never orphaned!
        let wrapped = "---\ntitle: t\n---\n\n# Body\n\n**Rests on:** [[a]]\n  [[b]]\n  [[c]]\n";
        let without_b = remove_relation(wrapped, "Rests on", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            without_b,
            "---\ntitle: t\n---\n\n# Body\n\n**Rests on:** [[a]]\n  [[c]]\n"
        );
        let promoted = remove_relation(wrapped, "Rests on", "[[a]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            promoted,
            "---\ntitle: t\n---\n\n# Body\n\n**Rests on:** [[b]]\n  [[c]]\n"
        );
        let single_promoted = remove_relation(&promoted, "Rests on", "[[b]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            single_promoted,
            "---\ntitle: t\n---\n\n# Body\n\n**Rests on:** [[c]]\n"
        );

        // 3. Entry token (`[[doc:F-9]]`) and malformed token (`[[doc:BAD_TOKEN]]`) removal.
        let tok_doc =
            "---\ntitle: t\n---\n\n## Relations\n\n**Rests on:** [[doc:F-9]], [[doc:BAD_TOKEN]]\n";
        let after_f9 = remove_relation(tok_doc, "Rests on", "[[doc:F-9]]")
            .unwrap()
            .unwrap();
        assert_eq!(
            after_f9,
            "---\ntitle: t\n---\n\n## Relations\n\n**Rests on:** [[doc:BAD_TOKEN]]\n"
        );
        let after_bad = remove_relation(&after_f9, "Rests on", "[[doc:BAD_TOKEN]]")
            .unwrap()
            .unwrap();
        assert_eq!(after_bad, "---\ntitle: t\n---\n");
    }
}
