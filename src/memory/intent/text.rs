//! Pure section functions: a document string in, a [`SectionChange`] out.
//!
//! A `subject` names a section by equality of normalised heading text (marks and case and inner
//! whitespace ignored), never by prefix or substring: [`locate`] finds the one heading and hands
//! the markdown edit engine that heading's exact text, so the engine's fuzzy tiers cannot bind a
//! neighbouring section. Among equal names the topic's section level wins over deeper twins.

use anyhow::{bail, Result};

use crate::tools::file_summary::{
    heading_level, parse_all_headings, resolve_section_range, HeadingInfo, HeadingQuery,
    SectionRange,
};
use crate::tools::markdown::edit_markdown::{perform_scoped_edit, perform_section_edit_ext};
use crate::tools::RecoverableError;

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
    match locate(doc, subject)? {
        Located::Found(found) => {
            let content = splice_paragraph(doc, &found.range, text)?;
            Ok(change(doc, content, &found.range))
        }
        Located::Missing { .. } => append_new_section(doc, subject, text),
    }
}

/// Replaces the body of the section `subject`, keeping its heading, or appends the section as
/// [`append_to_section`] does when it does not exist. The body replaces everything under the
/// heading, deeper subsections included.
pub(crate) fn replace_section(doc: &str, subject: &str, text: &str) -> Result<SectionChange> {
    let found = match locate(doc, subject)? {
        Located::Found(found) => found,
        Located::Missing { .. } => return append_new_section(doc, subject, text),
    };
    let range = &found.range;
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
        perform_section_edit_ext(doc, found.query(), "replace", Some(&body), None, false)?;
    Ok(change(doc, content, range))
}

/// Replaces `old_string` by `new_string` inside the section `subject`. `old_string` must occur
/// exactly once there.
pub(crate) fn edit_in_section(
    doc: &str,
    subject: &str,
    old_string: &str,
    new_string: &str,
) -> Result<SectionChange> {
    let found = require(doc, subject)?;
    let content = perform_scoped_edit(doc, found.query(), old_string, new_string, false)?;
    Ok(change(doc, content, &found.range))
}

/// Removes the section `subject` with its subsections. A missing section is an error.
pub(crate) fn drop_section(doc: &str, subject: &str) -> Result<SectionChange> {
    let found = require(doc, subject)?;
    let range = &found.range;
    let content = perform_section_edit_ext(doc, found.query(), "remove", None, None, false)?;
    // The next section moves up onto the removed heading's line, so `change` would report it as
    // this one's new text.
    Ok(SectionChange {
        content,
        old_section: section_text(doc, range.heading_line, range.end_line),
        new_section: String::new(),
    })
}

/// A section found by [`locate`]: the heading the engine is handed and where it is.
struct Found {
    /// The heading's raw text (`"## S5"`), which the engine's exact tier matches byte for byte.
    heading: String,
    /// Which of the headings with this exact text it is, 1-indexed, so the engine never has to
    /// choose between identical headings.
    occurrence: usize,
    range: SectionRange,
}

impl Found {
    fn query(&self) -> HeadingQuery<'_> {
        HeadingQuery::new(&self.heading, Some(self.occurrence))
    }
}

enum Located {
    Found(Found),
    /// No heading has the subject's name. `nearest` lists up to five existing heading names that
    /// resemble it, for the error that names them.
    Missing {
        nearest: Vec<String>,
    },
}

/// A heading's name for comparison: the `#` marks and surrounding whitespace removed, inner
/// whitespace runs collapsed to one space, lowercased.
fn normalize(name: &str) -> String {
    name.trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Finds the one heading whose normalised name equals the normalised `subject`. The engine's
/// prefix and substring tiers never decide which section a verb touches: the engine is handed the
/// matched heading's exact text.
///
/// When several headings share the name, the ones at the topic's section level (the shallowest
/// level >= 2; or the level the subject spells with `#` marks) win over deeper twins. Two at that
/// level are an error naming both lines.
fn locate(doc: &str, subject: &str) -> Result<Located> {
    let subject = subject.trim();
    if subject.contains(['\n', '\r']) {
        bail!("the section name {subject:?} spans more than one line");
    }
    let wanted = normalize(subject);
    if wanted.is_empty() {
        bail!("the section name is empty");
    }
    let headings = parse_all_headings(doc);
    let named: Vec<&HeadingInfo> = headings
        .iter()
        .filter(|h| normalize(&h.text) == wanted)
        .collect();
    let topic_level = headings
        .iter()
        .map(|h| h.level)
        .filter(|level| *level >= 2)
        .min()
        .unwrap_or(2);
    let level = heading_level(subject).unwrap_or(topic_level);
    let at_level: Vec<&HeadingInfo> = named.iter().copied().filter(|h| h.level == level).collect();
    let candidates = if at_level.is_empty() { named } else { at_level };

    match candidates.as_slice() {
        [] => Ok(Located::Missing {
            nearest: nearest_names(&headings, &wanted),
        }),
        [h] => {
            let occurrence = headings
                .iter()
                .take_while(|other| other.line <= h.line)
                .filter(|other| other.text == h.text)
                .count();
            let found = Found {
                heading: h.text.clone(),
                occurrence,
                range: resolve_section_range(doc, HeadingQuery::new(&h.text, Some(occurrence)))?,
            };
            Ok(Located::Found(found))
        }
        several => {
            let lines: Vec<String> = several.iter().map(|h| h.line.to_string()).collect();
            Err(RecoverableError::with_hint(
                format!(
                    "heading '{}' found {} times (lines {})",
                    subject,
                    several.len(),
                    lines.join(", ")
                ),
                "Rename one of them, or address the section by a heading text that is unique.",
            )
            .with_extra("heading_ambiguous", serde_json::json!(true))
            .with_extra(
                "occurrences",
                serde_json::json!(several.iter().map(|h| h.line).collect::<Vec<_>>()),
            )
            .into())
        }
    }
}

/// Up to five existing heading names that resemble `wanted` (already normalised): the ones that
/// contain it or are contained in it first, then the ones sharing a word with it, each group in
/// document order. When nothing resembles it, the first five headings, so the error always lists
/// something to pick from.
fn nearest_names(headings: &[HeadingInfo], wanted: &str) -> Vec<String> {
    let words: Vec<&str> = wanted.split(' ').collect();
    let mut contained = Vec::new();
    let mut sharing = Vec::new();
    for h in headings {
        let name = normalize(&h.text);
        if name.is_empty() {
            continue;
        }
        let shown = h.text.trim_start_matches('#').trim().to_string();
        if name.contains(wanted) || wanted.contains(name.as_str()) {
            contained.push(shown);
        } else if name.split(' ').any(|w| words.contains(&w)) {
            sharing.push(shown);
        }
    }
    let mut nearest: Vec<String> = contained.into_iter().chain(sharing).collect();
    if nearest.is_empty() {
        nearest = headings
            .iter()
            .map(|h| h.text.trim_start_matches('#').trim().to_string())
            .filter(|name| !name.is_empty())
            .collect();
    }
    nearest.truncate(5);
    nearest
}

/// The section `subject` names, or an error naming it and its nearest headings.
fn require(doc: &str, subject: &str) -> Result<Found> {
    match locate(doc, subject)? {
        Located::Found(found) => Ok(found),
        Located::Missing { nearest } => Err(RecoverableError::with_hint(
            format!("section {:?} not found", subject.trim()),
            format!("nearest headings: {}", nearest.join(", ")),
        )
        .into()),
    }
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
fn append_new_section(doc: &str, subject: &str, text: &str) -> Result<SectionChange> {
    let body = normalized_text(doc, text)?;
    let eol = if doc.contains("\r\n") { "\r\n" } else { "\n" };
    let subject = subject.trim();
    let heading = if heading_level(subject).is_some() {
        subject.to_string()
    } else {
        format!("## {subject}")
    };
    let content = format!("{doc}{eol}{heading}{eol}{eol}{body}{eol}");
    let new_section = match locate(&content, subject)? {
        Located::Found(found) => {
            section_text(&content, found.range.heading_line, found.range.end_line)
        }
        Located::Missing { .. } => String::new(),
    };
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

    #[test]
    fn append_creates_s1_when_only_s10_exists_and_leaves_s10_untouched() {
        let doc = "# T\n\n## S10\n\nten body\n\n## S2\n\ntwo body\n";
        let change = append_to_section(doc, "S1", "one fact").unwrap();
        assert_eq!(
            change.content,
            format!("{doc}\n## S1\n\none fact\n"),
            "S1 is created at the end; S10 keeps every byte"
        );
        assert_eq!(change.old_section, "");
    }

    #[test]
    fn replace_creates_s1_when_only_s10_exists() {
        let doc = "# T\n\n## S10\n\nten body\n";
        let change = replace_section(doc, "S1", "one state").unwrap();
        assert_eq!(change.content, format!("{doc}\n## S1\n\none state\n"));
        assert_eq!(change.old_section, "");
    }

    #[test]
    fn drop_of_s1_with_only_s10_refuses_naming_s10_and_removes_nothing() {
        let doc = "# T\n\n## S10\n\nten body\n\n## Other\n\nbody\n";
        let err = drop_section(doc, "S1").unwrap_err().to_string();
        assert!(err.contains("S1"), "names the subject: {err}");
        assert!(err.contains("S10"), "lists the nearest heading: {err}");
        // The refusal is the only effect: the function is pure, and nothing was returned to write.
        assert!(drop_section(doc, "S1").is_err());
    }

    #[test]
    fn edit_of_absent_subject_lists_nearest_headings_and_changes_nothing() {
        let doc =
            "## Build commands\n\ncargo build\n\n## Build cache\n\ncache\n\n## Unrelated\n\nzzz\n";
        let err = edit_in_section(doc, "Build", "cargo build", "cargo check")
            .unwrap_err()
            .to_string();
        assert!(err.contains("\"Build\""), "names the subject: {err}");
        assert!(
            err.contains("Build commands"),
            "lists a near heading: {err}"
        );
        assert!(err.contains("Build cache"), "lists a near heading: {err}");
        assert!(
            !err.contains("Unrelated"),
            "an unrelated heading is not near: {err}"
        );
    }

    #[test]
    fn subject_match_ignores_case_and_inner_whitespace() {
        let doc = "## Build   Commands\n\ncargo build\n\n## Other\n\nbody\n";
        for subject in [
            "build commands",
            "BUILD COMMANDS",
            "  Build  Commands ",
            "## build commands",
        ] {
            let change = edit_in_section(doc, subject, "cargo build", "cargo check").unwrap();
            assert_eq!(
                change.content, "## Build   Commands\n\ncargo check\n\n## Other\n\nbody\n",
                "subject {subject:?}"
            );
        }
    }
}
