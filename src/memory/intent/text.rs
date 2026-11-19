//! Pure section functions: a document string in, a [`SectionChange`] out.
//!
//! A section is found through the markdown edit engine's own heading resolver
//! (`resolve_section_range`), so its tiers and its refusal of an ambiguous heading are the
//! engine's, not a second copy. A `subject` written without `#` names a section at the topic's
//! section level, the shallowest heading below the title (`H2` when there is none), by turning it
//! into `"{hashes} {subject}"`. A `subject` that already opens with `#` is passed through as given.

use anyhow::{bail, Result};

use crate::tools::file_summary::{
    heading_level, parse_all_headings, resolve_section_range, SectionRange,
};
use crate::tools::markdown::edit_markdown::{perform_scoped_edit, perform_section_edit_ext};

/// What a section function did: the whole new document and the matched section's text before and
/// after. A section's text runs from its heading line through the line before the next heading of
/// the same or a shallower level, so it includes its deeper subsections and its trailing blank
/// lines. It is empty when the section did not exist (`old_section`) or was removed
/// (`new_section`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SectionChange {
    pub content: String,
    pub old_section: String,
    pub new_section: String,
}

/// Appends `text` as a new paragraph at the end of the section `subject`. When no such section
/// exists, appends `\n## {subject}\n\n{text}\n` at the end of `doc`.
pub(crate) fn append_to_section(doc: &str, subject: &str, text: &str) -> Result<SectionChange> {
    let query = section_query(doc, subject)?;
    match resolve(doc, &query)? {
        Some(range) => {
            let content = splice_paragraph(doc, &range, text)?;
            Ok(change(doc, content, &range))
        }
        None => append_new_section(doc, subject, &query, text),
    }
}

/// Replaces the body of the section `subject`, keeping its heading, or appends the section as
/// [`append_to_section`] does when it does not exist. The body replaces everything under the
/// heading, deeper subsections included.
pub(crate) fn replace_section(doc: &str, subject: &str, text: &str) -> Result<SectionChange> {
    let query = section_query(doc, subject)?;
    let Some(range) = resolve(doc, &query)? else {
        return append_new_section(doc, subject, &query, text);
    };
    let body = normalized_text(doc, text)?;
    // The engine reads a first line that is a heading of the section's own level as the section's
    // new heading, which would drop the one this function promises to keep.
    if body
        .lines()
        .next()
        .and_then(|l| heading_level(l.trim_end()))
        == Some(range.level)
    {
        bail!(
            "the new body of section {:?} opens with a level-{} heading, which would replace the \
             section heading; start the body with text, or with a deeper heading",
            range.heading_text,
            range.level
        );
    }
    let content =
        perform_section_edit_ext(doc, query.as_str(), "replace", Some(&body), None, false)?;
    Ok(change(doc, content, &range))
}

/// Replaces `old_string` by `new_string` inside the section `subject`. `old_string` must occur
/// exactly once there.
pub(crate) fn edit_in_section(
    doc: &str,
    subject: &str,
    old_string: &str,
    new_string: &str,
) -> Result<SectionChange> {
    let query = section_query(doc, subject)?;
    let range = require(doc, &query)?;
    let content = perform_scoped_edit(doc, query.as_str(), old_string, new_string, false)?;
    Ok(change(doc, content, &range))
}

/// Removes the section `subject` with its subsections. A missing section is an error.
pub(crate) fn drop_section(doc: &str, subject: &str) -> Result<SectionChange> {
    let query = section_query(doc, subject)?;
    let range = require(doc, &query)?;
    let content = perform_section_edit_ext(doc, query.as_str(), "remove", None, None, false)?;
    // The next section moves up onto the removed heading's line, so `change` would report it as
    // this one's new text.
    Ok(SectionChange {
        content,
        old_section: section_text(doc, range.heading_line, range.end_line),
        new_section: String::new(),
    })
}

/// The heading query for `subject`: as given when it opens with `#`, else at the topic's section
/// level.
fn section_query(doc: &str, subject: &str) -> Result<String> {
    let subject = subject.trim();
    if subject.is_empty() {
        bail!("the section name is empty");
    }
    if subject.contains(['\n', '\r']) {
        bail!("the section name {subject:?} spans more than one line");
    }
    if heading_level(subject).is_some() {
        return Ok(subject.to_string());
    }
    let level = parse_all_headings(doc)
        .iter()
        .map(|h| h.level)
        .filter(|level| *level >= 2)
        .min()
        .unwrap_or(2);
    Ok(format!("{} {subject}", "#".repeat(level)))
}

/// The section `query` names: `Ok(None)` when no heading matches, an error when several do.
fn resolve(doc: &str, query: &str) -> Result<Option<SectionRange>> {
    match resolve_section_range(doc, query) {
        Ok(range) => Ok(Some(range)),
        // Ambiguity is not absence: appending a second copy of a heading that is already there
        // twice would only deepen it.
        Err(e) if e.extra.contains_key("heading_ambiguous") => Err(e.into()),
        Err(_) => Ok(None),
    }
}

/// The section `query` names, or the resolver's own error (which lists the available headings).
fn require(doc: &str, query: &str) -> Result<SectionRange> {
    Ok(resolve_section_range(doc, query)?)
}

/// `text` with surrounding newlines removed and the document's line ending, or an error when
/// nothing is left.
fn normalized_text(doc: &str, text: &str) -> Result<String> {
    let trimmed = text.trim_matches(['\r', '\n']);
    if trimmed.trim().is_empty() {
        bail!("the text is empty");
    }
    let lf = trimmed.replace("\r\n", "\n");
    Ok(if doc.contains("\r\n") {
        lf.replace('\n', "\r\n")
    } else {
        lf
    })
}

/// Appends the missing section at the end of `doc`.
fn append_new_section(doc: &str, subject: &str, query: &str, text: &str) -> Result<SectionChange> {
    let body = normalized_text(doc, text)?;
    let eol = if doc.contains("\r\n") { "\r\n" } else { "\n" };
    let subject = subject.trim();
    let heading = if heading_level(subject).is_some() {
        subject.to_string()
    } else {
        format!("## {subject}")
    };
    let content = format!("{doc}{eol}{heading}{eol}{eol}{body}{eol}");
    let new_section = resolve_section_range(&content, query)
        .map(|range| section_text(&content, range.heading_line, range.end_line))
        .unwrap_or_default();
    Ok(SectionChange {
        content,
        old_section: String::new(),
        new_section,
    })
}

/// Inserts `text` as a paragraph after the last non-blank line of the section, leaving the blank
/// lines that followed it where they were.
fn splice_paragraph(doc: &str, range: &SectionRange, text: &str) -> Result<String> {
    let body = normalized_text(doc, text)?;
    let eol = if doc.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = doc.split_inclusive('\n').collect();
    let heading_idx = range.heading_line - 1;
    let mut tail = range.end_line.min(lines.len());
    while tail > heading_idx + 1 && lines[tail - 1].trim().is_empty() {
        tail -= 1;
    }
    let mut out = lines[..tail].concat();
    if !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(eol);
    out.push_str(&body);
    out.push_str(eol);
    // Text that sat directly under the next heading keeps a blank line between them.
    if lines.get(tail).is_some_and(|next| !next.trim().is_empty()) {
        out.push_str(eol);
    }
    out.push_str(&lines[tail..].concat());
    Ok(out)
}

/// Lines `heading_line..=end_line` (1-indexed) of `doc`, as written.
fn section_text(doc: &str, heading_line: usize, end_line: usize) -> String {
    doc.split_inclusive('\n')
        .skip(heading_line - 1)
        .take(end_line + 1 - heading_line)
        .collect()
}

/// The change from `doc` to `content` for the section `range` located in `doc`. The edits above
/// all leave every line before the section's heading alone, so the section starts on the same
/// line in `content`; when that line is no longer a heading the section is gone.
fn change(doc: &str, content: String, range: &SectionRange) -> SectionChange {
    let old_section = section_text(doc, range.heading_line, range.end_line);
    let new_section = parse_all_headings(&content)
        .iter()
        .find(|h| h.line == range.heading_line && h.level == range.level)
        .map(|h| section_text(&content, h.line, h.end_line))
        .unwrap_or_default();
    SectionChange {
        content,
        old_section,
        new_section,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `# Title`, an intro, then `## S0` .. `## S9`, each `## S{i}\n\nbody {i}\n` with a blank line
    /// between sections.
    fn ten_sections() -> String {
        let mut doc = String::from("# Title\n\nintro line\n\n");
        for i in 0..10 {
            doc.push_str(&format!("## S{i}\n\nbody {i}\n"));
            if i < 9 {
                doc.push('\n');
            }
        }
        doc
    }

    /// Split into the preamble and one string per `## ` section, byte for byte.
    fn split_sections(doc: &str) -> Vec<String> {
        let mut parts: Vec<String> = vec![String::new()];
        for line in doc.split_inclusive('\n') {
            if line.starts_with("## ") {
                parts.push(String::new());
            }
            parts.last_mut().unwrap().push_str(line);
        }
        parts
    }

    #[test]
    fn append_to_one_of_ten_sections_leaves_the_other_nine_byte_identical() {
        let doc = ten_sections();
        let change = append_to_section(&doc, "S5", "a new fact").unwrap();

        let before = split_sections(&doc);
        let after = split_sections(&change.content);
        assert_eq!(before.len(), 11, "preamble + ten sections");
        assert_eq!(after.len(), 11, "no section was added or lost");
        // index 0 is the preamble, so S5 is index 6.
        for i in (0..11).filter(|i| *i != 6) {
            assert_eq!(after[i], before[i], "part {i} must be byte-identical");
        }
        assert_eq!(
            after[6], "## S5\n\nbody 5\n\na new fact\n\n",
            "the new paragraph lands at the end of S5, after a blank line"
        );
    }

    #[test]
    fn append_to_the_last_section_without_a_trailing_blank_line_adds_a_paragraph() {
        let doc = ten_sections(); // ends "body 9\n"
        let change = append_to_section(&doc, "S9", "tail fact").unwrap();
        let after = split_sections(&change.content);
        assert_eq!(after[10], "## S9\n\nbody 9\n\ntail fact\n");

        let no_newline = "## A\n\nlast line";
        let change = append_to_section(no_newline, "A", "more").unwrap();
        assert_eq!(change.content, "## A\n\nlast line\n\nmore\n");
    }

    #[test]
    fn append_directly_under_the_next_heading_keeps_a_blank_line_on_both_sides() {
        let doc = "## A\n\nbody\n## B\n\nother\n";
        let change = append_to_section(doc, "A", "added").unwrap();
        assert_eq!(change.content, "## A\n\nbody\n\nadded\n\n## B\n\nother\n");
    }

    #[test]
    fn append_to_a_missing_section_adds_it_at_the_end() {
        let doc = "# Title\n\n## Alpha\n\nalpha body\n";
        let change = append_to_section(doc, "Gamma", "gamma fact").unwrap();
        assert_eq!(
            change.content,
            format!("{doc}\n## Gamma\n\ngamma fact\n"),
            "the original bytes are a prefix and the section is appended verbatim"
        );
    }

    #[test]
    fn replace_section_keeps_the_heading_and_swaps_the_body() {
        let doc = "# Title\n\n## Now\n\nold state\nmore old state\n\n## Other\n\nuntouched\n";
        let change = replace_section(doc, "Now", "fresh state").unwrap();
        assert_eq!(
            change.content,
            "# Title\n\n## Now\n\nfresh state\n\n## Other\n\nuntouched\n"
        );
    }

    #[test]
    fn replace_section_of_a_missing_subject_appends_it() {
        let doc = "## Alpha\n\nalpha body\n";
        let change = replace_section(doc, "Now", "fresh state").unwrap();
        assert_eq!(change.content, format!("{doc}\n## Now\n\nfresh state\n"));
    }

    #[test]
    fn replace_section_refuses_a_body_that_would_swallow_the_heading() {
        let doc = "## Now\n\nold\n";
        let err = replace_section(doc, "Now", "## Now\n\nreplacement heading").unwrap_err();
        assert!(
            err.to_string().contains("heading"),
            "the refusal names the heading problem: {err}"
        );
    }

    #[test]
    fn edit_in_section_replaces_one_occurrence_inside_the_section_only() {
        // `token` also occurs in S1, which must stay as it was.
        let doc = "## S0\n\nthe token here\n\n## S1\n\nthe token there\n";
        let change = edit_in_section(doc, "S0", "token", "word").unwrap();
        assert_eq!(
            change.content,
            "## S0\n\nthe word here\n\n## S1\n\nthe token there\n"
        );
    }

    #[test]
    fn edit_in_section_refuses_an_old_string_that_occurs_twice() {
        let doc = "## S0\n\ntoken one\ntoken two\n";
        let err = edit_in_section(doc, "S0", "token", "word").unwrap_err();
        assert!(
            err.to_string().contains("2 times"),
            "the error names the count: {err}"
        );
    }

    #[test]
    fn edit_in_section_refuses_an_absent_old_string() {
        let doc = "## S0\n\nsome body\n\n## S1\n\nneedle lives here\n";
        // `needle` is in S1, not in S0: a section-scoped edit must not find it.
        let err = edit_in_section(doc, "S0", "needle", "pin").unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("not found"),
            "the refusal says the text was not found: {message}"
        );
    }

    #[test]
    fn edit_in_section_matches_across_crlf_line_endings() {
        let doc = "## A\r\n\r\nline one\r\nline two\r\n\r\n## B\r\n\r\nother\r\n";
        let change = edit_in_section(doc, "A", "line one\nline two", "x\ny").unwrap();
        assert_eq!(
            change.content, "## A\r\n\r\nx\r\ny\r\n\r\n## B\r\n\r\nother\r\n",
            "the replacement takes the section's CRLF endings and B is untouched"
        );
    }

    #[test]
    fn a_subject_matching_two_headings_is_refused_naming_both_lines() {
        let doc = "## Dup\n\nfirst\n\n## Other\n\nmiddle\n\n## Dup\n\nsecond\n";
        // `## Dup` sits on lines 1 and 9.
        for result in [
            append_to_section(doc, "Dup", "x"),
            replace_section(doc, "Dup", "x"),
            edit_in_section(doc, "Dup", "first", "x"),
            drop_section(doc, "Dup"),
        ] {
            let message = result.unwrap_err().to_string();
            assert!(
                message.contains('1') && message.contains('9') && message.contains("2 times"),
                "the refusal names both heading lines: {message}"
            );
        }
    }

    #[test]
    fn drop_section_removes_the_section_and_its_subsections_only() {
        let doc = "# T\n\n## A\n\nalpha\n\n### Sub\n\nsub\n\n## B\n\nbeta\n";
        let change = drop_section(doc, "A").unwrap();
        assert_eq!(change.content, "# T\n\n## B\n\nbeta\n");
    }

    #[test]
    fn drop_section_of_a_missing_subject_is_an_error() {
        let doc = "## Alpha\n\nalpha body\n";
        let err = drop_section(doc, "Nothing").unwrap_err();
        assert!(
            err.to_string().contains("not found"),
            "the refusal says the section is missing: {err}"
        );
    }

    #[test]
    fn a_subject_is_matched_at_the_topics_section_level() {
        // The topic's sections are `##`; `Child` is a `###` inside Parent. A bare subject names
        // the `##` level, so `Parent` resolves to the `##` heading and ignores the `###`.
        let doc = "# T\n\n## Parent\n\nparent body\n\n### Parent\n\nnested twin\n";
        let change = append_to_section(doc, "Parent", "added").unwrap();
        assert!(
            change.content.contains("nested twin\n\nadded\n"),
            "appended at the end of the `##` section, which includes its `###` child: {:?}",
            change.content
        );
    }

    #[test]
    fn a_subject_that_is_empty_or_spans_lines_is_refused() {
        let doc = "## A\n\nbody\n";
        assert!(append_to_section(doc, "  ", "x").is_err());
        assert!(append_to_section(doc, "A\n## Injected", "x").is_err());
        assert!(append_to_section(doc, "A", " \n ").is_err(), "empty text");
    }

    #[test]
    fn section_change_reports_old_and_new_section_text() {
        let doc = "# T\n\n## A\n\nalpha\n\n### Sub\n\nsub\n\n## B\n\nbeta\n";
        let old_a = "## A\n\nalpha\n\n### Sub\n\nsub\n\n";

        let appended = append_to_section(doc, "A", "more").unwrap();
        assert_eq!(appended.old_section, old_a);
        assert_eq!(
            appended.new_section,
            "## A\n\nalpha\n\n### Sub\n\nsub\n\nmore\n\n"
        );

        let replaced = replace_section(doc, "A", "new body").unwrap();
        assert_eq!(replaced.old_section, old_a);
        assert_eq!(replaced.new_section, "## A\n\nnew body\n\n");

        let edited = edit_in_section(doc, "A", "alpha", "ALPHA").unwrap();
        assert_eq!(edited.old_section, old_a);
        assert_eq!(edited.new_section, "## A\n\nALPHA\n\n### Sub\n\nsub\n\n");

        let dropped = drop_section(doc, "A").unwrap();
        assert_eq!(dropped.old_section, old_a);
        assert_eq!(dropped.new_section, "", "a removed section has no new text");

        let created = append_to_section(doc, "C", "gamma").unwrap();
        assert_eq!(created.old_section, "", "a missing section has no old text");
        assert_eq!(created.new_section, "## C\n\ngamma\n");
    }
}
