//! Pure section functions: a document string in, a [`SectionChange`] out.
//!
//! A `subject` names a section by equality of normalised heading text (case, inner whitespace and
//! inline formatting ignored), never by prefix or substring: [`locate`] finds the one heading and
//! hands the markdown edit engine that heading's exact text, so the engine's fuzzy tiers cannot
//! bind a neighbouring section.
//!
//! A bare subject names a section at the topic's section level (the shallowest level from `##`
//! down, `##` when there is none), so it never binds the document's `# Title` nor a nested
//! subsection; a name that exists only at another level, or at several, is refused and the agent is
//! told to spell the level (`### Notes`). A subject spelled with `#` marks names that level only.
//! A section that does not exist is created at the topic's level, or at the spelled one when it is
//! that level or deeper; a spelled level shallower than the topic's is refused, because the new
//! heading would move the topic's section level.
//!
//! A write keeps its section whole or is refused before anything is written: the text may not hold,
//! on any line and outside a code fence, a heading of the section's level or shallower, nor leave a
//! code fence open, nor open or close one around lines outside the section; the section's extent
//! after the write is its old extent plus the lines written. In a topic whose own fences do not
//! balance, every fence line reads as text, and a section write or drop that would balance them is
//! refused: the document does not show which fence is the stray one. Its fences are fixed by
//! rewriting the whole document: a topic with `write`, a box entry with a box `edit`.

use anyhow::Result;

use crate::error::RecoverableError;
use crate::markdown::headings::{
    heading_level, parse_all_headings, resolve_section_range, strip_inline_formatting, HeadingInfo,
    HeadingQuery, SectionRange,
};
use crate::markdown::section_edit::{perform_scoped_edit, perform_section_edit_ext};
use crate::util::markdown_fence::{fences_balanced, unclosed_fence_line};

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
    /// The text the write actually changed or inserted; only anchors cited here are re-hashed.
    pub touched_text: String,
}

/// Appends `text` as a new paragraph at the end of the section `subject`. When no such section
/// exists, appends `\n{hashes} {subject}\n\n{text}\n` at the end of `doc`, where `hashes` is the
/// topic's section level (`##` unless the document's sections are deeper).
pub(crate) fn append_to_section(doc: &str, subject: &str, text: &str) -> Result<SectionChange> {
    match locate(doc, subject)? {
        Located::Found(found) => {
            let content = splice_paragraph(doc, &found.range, text)?;
            keep_whole(doc, &content, &found.range, "text added to section", text)?;
            Ok(change(doc, content, &found.range, text.to_string()))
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
    let content = splice_body(doc, &found.range, text)?;
    keep_whole(doc, &content, &found.range, "new body of section", text)?;
    let mut changed = change(doc, content, &found.range, String::new());
    changed.touched_text = changed.new_section.clone();
    Ok(changed)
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
    keep_whole(
        doc,
        &content,
        &found.range,
        "`new_string` for section",
        new_string,
    )?;
    Ok(change(
        doc,
        content,
        &found.range,
        format!("{old_string}\n{new_string}"),
    ))
}

/// Removes the section `subject` with its subsections. A missing section is an error, and so is a
/// drop that would balance a document whose own fences do not balance: removing a fence line there
/// can turn a real heading elsewhere into code (the rule of [`check_whole`]). A drop on a balanced
/// document keeps the balance, because a section starts and ends outside any fence.
pub(crate) fn drop_section(doc: &str, subject: &str) -> Result<SectionChange> {
    let found = require(doc, subject)?;
    let range = &found.range;
    let content = perform_section_edit_ext(doc, found.query(), "remove", None, None, false)?;
    if !fences_balanced(doc.lines()) && fences_balanced(content.lines()) {
        let act = format!("dropping section {:?}", range.heading_text);
        return Err(balancing_refusal(doc, &act, false));
    }
    // The next section moves up onto the removed heading's line, so `change` would report it as
    // this one's new text.
    Ok(SectionChange {
        content,
        old_section: section_text(doc, range.heading_line, range.end_line),
        new_section: String::new(),
        touched_text: String::new(),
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
    let name = name.trim();
    // Only a real marker (1-6 `#` and a space) is a level; `#1 priority` is a name.
    let name = if heading_level(name).is_some() {
        name.trim_start_matches('#')
    } else {
        name
    };
    strip_inline_formatting(name).to_lowercase()
}

/// The topic's section level: the shallowest heading level from `##` down, `##` when there is no
/// such heading. This is the boundary `memory/filter.rs` splits a topic on, so a section created at
/// this level stays addressable by `sections=`.
fn topic_level(headings: &[HeadingInfo]) -> usize {
    headings
        .iter()
        .map(|h| h.level)
        .filter(|level| *level >= 2)
        .min()
        .unwrap_or(2)
}

/// A refusal of the caller's input: `RecoverableError`, so the agent gets the hint and retries.
fn refuse(message: impl Into<String>, hint: impl Into<String>) -> anyhow::Error {
    RecoverableError::with_hint(message, hint).into()
}

/// The lines of `headings` as `"3, 7"`.
fn line_list(headings: &[&HeadingInfo]) -> String {
    headings
        .iter()
        .map(|h| h.line.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Finds the one heading whose normalised name equals the normalised `subject`. The engine's
/// prefix and substring tiers never decide which section a verb touches: the engine is handed the
/// matched heading's exact text.
///
/// When several headings share the name, the ones at the topic's section level (the shallowest
/// level >= 2; or the level the subject spells with `#` marks) win over deeper twins. Two at that
/// level are an error naming both lines. A level-1 heading (the document title) is never a
/// candidate, bare or spelled.
fn locate(doc: &str, subject: &str) -> Result<Located> {
    let subject = subject.trim();
    if subject.contains(['\n', '\r']) {
        return Err(refuse(
            format!("the section name {subject:?} spans more than one line"),
            "pass the section name as one line of text, without line breaks",
        ));
    }
    let wanted = normalize(subject);
    if wanted.is_empty() || subject.chars().all(|c| c == '#') {
        return Err(refuse(
            "the section name is empty",
            "pass the name of the section, e.g. \"Build commands\"",
        ));
    }
    let headings = parse_all_headings(doc);
    let spelled = heading_level(subject);
    // The `# Title` is not a section: its range runs to the end of the document, so binding it
    // would let a verb replace, drop or append to the whole topic. No spelling reaches it.
    if spelled == Some(1) {
        return Err(refuse(
            format!("the `# ...` heading is the document title, not a section ({subject:?})"),
            "the `# ...` heading is the document title, not a section; spell a section with `##` \
             or deeper, or choose another name",
        ));
    }
    let named: Vec<&HeadingInfo> = headings
        .iter()
        .filter(|h| h.level >= 2 && normalize(&h.text) == wanted)
        .collect();
    if spelled.is_none()
        && named.is_empty()
        && headings
            .iter()
            .any(|h| h.level == 1 && normalize(&h.text) == wanted)
    {
        return Err(refuse(
            format!("{subject:?} is the document title, not a section"),
            "that is the document title, not a section; choose another name",
        ));
    }
    let topic = topic_level(&headings);

    let candidates: Vec<&HeadingInfo> = match spelled {
        // Spelled with `#` marks: that level only.
        Some(level) => named.iter().copied().filter(|h| h.level == level).collect(),
        None => {
            let mut levels: Vec<usize> = named.iter().map(|h| h.level).collect();
            levels.sort_unstable();
            levels.dedup();
            match levels.as_slice() {
                [] => Vec::new(),
                [level] if *level == topic => named,
                [level] => {
                    let spelled = format!("{} {subject}", "#".repeat(*level));
                    return Err(refuse(
                        format!(
                            "section {subject:?} exists only as a level-{level} heading (line {}), \
                             not at this topic's section level {topic}",
                            line_list(&named)
                        ),
                        format!("spell the level, e.g. `{spelled}`, or choose another name"),
                    ));
                }
                _ => {
                    return Err(refuse(
                        format!(
                            "heading '{subject}' found at {} levels (lines {})",
                            levels.len(),
                            line_list(&named)
                        ),
                        format!(
                            "spell the level with # marks, e.g. `{} {subject}`, or rename one of \
                             the headings",
                            "#".repeat(topic)
                        ),
                    ));
                }
            }
        }
    };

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
        several => Err(RecoverableError::with_hint(
            format!(
                "heading '{}' found {} times (lines {})",
                subject,
                several.len(),
                line_list(several)
            ),
            "Headings compare without regard to case, extra whitespace or inline formatting; \
             rename one of them so the name is unique.",
        )
        .with_extra("heading_ambiguous", serde_json::json!(true))
        .with_extra(
            "occurrences",
            serde_json::json!(several.iter().map(|h| h.line).collect::<Vec<_>>()),
        )
        .into()),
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
        Located::Missing { nearest } => {
            let hint = if nearest.is_empty() {
                "this document has no headings, so there is no section to change; `add` creates \
                 the section"
                    .to_string()
            } else {
                format!(
                    "nearest headings: {}; use one of these, or `add` creates the section",
                    nearest.join(", ")
                )
            };
            Err(refuse(
                format!("section {:?} not found", subject.trim()),
                hint,
            ))
        }
    }
}

/// `text` with surrounding newlines removed and the document's line ending, or an error when
/// nothing is left.
fn normalized_text(doc: &str, text: &str) -> Result<String> {
    let trimmed = text.trim_matches(['\r', '\n']);
    if trimmed.trim().is_empty() {
        return Err(refuse(
            "the text is empty",
            "pass the text to write; it must hold more than whitespace",
        ));
    }
    let lf = trimmed.replace("\r\n", "\n");
    Ok(if doc.contains("\r\n") {
        lf.replace('\n', "\r\n")
    } else {
        lf
    })
}

/// The line ending `doc` is written with: CRLF when it holds one, else LF.
fn eol_of(doc: &str) -> &'static str {
    if doc.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Appends the missing section at the end of `doc`.
fn append_new_section(doc: &str, subject: &str, text: &str) -> Result<SectionChange> {
    let body = normalized_text(doc, text)?;
    let eol = eol_of(doc);
    let subject = subject.trim();
    let headings = parse_all_headings(doc);
    let topic = topic_level(&headings);
    let heading = match heading_level(subject) {
        // A heading shallower than the topic's sections would become the shallowest one and move
        // the section level: every bare subject of the existing sections, and the boundary
        // `sections=` splits the topic on (`memory/filter.rs`), would change with it.
        Some(level) if level < topic => {
            let name = subject.trim_start_matches('#').trim();
            return Err(refuse(
                format!(
                    "section {subject:?} would be a level-{level} heading, shallower than this \
                     topic's sections (level {topic}), and would move the topic's section level"
                ),
                format!(
                    "pass the bare name `{name}` (it is created at the topic's level), or spell \
                     the topic's level, e.g. `{} {name}`",
                    "#".repeat(topic)
                ),
            ));
        }
        Some(_) => subject.to_string(),
        None => format!("{} {subject}", "#".repeat(topic)),
    };
    let level = heading_level(&heading).unwrap_or(2);
    let content = format!("{doc}{eol}{heading}{eol}{eol}{body}{eol}");
    // The heading starts right after `doc` and the line ending that separates it.
    let heading_line = content[..doc.len() + eol.len()].matches('\n').count() + 1;
    let before: Vec<(usize, &str)> = headings
        .iter()
        .map(|h| (h.level, h.text.as_str()))
        .collect();
    let end_line = check_whole(
        doc,
        &content,
        heading_line,
        level,
        content.lines().count(),
        &before,
        &Written {
            section: &heading,
            what: "text of the new section",
            text,
        },
    )?;
    let new_section = section_text(&content, heading_line, end_line);
    Ok(SectionChange {
        content,
        old_section: String::new(),
        touched_text: new_section.clone(),
        new_section,
    })
}

/// Inserts `text` as a paragraph after the last non-blank line of the section, leaving the blank
/// lines that followed it where they were.
fn splice_paragraph(doc: &str, range: &SectionRange, text: &str) -> Result<String> {
    let body = normalized_text(doc, text)?;
    let eol = eol_of(doc);
    let lines: Vec<&str> = doc.split_inclusive('\n').collect();
    let tail = section_tail(&lines, range);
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

/// The index just past the last non-blank line of the section `range` in `lines`, never before the
/// line after its heading.
fn section_tail(lines: &[&str], range: &SectionRange) -> usize {
    let heading_idx = range.heading_line - 1;
    let mut tail = range.end_line.min(lines.len());
    while tail > heading_idx + 1 && lines[tail - 1].trim().is_empty() {
        tail -= 1;
    }
    tail
}

/// Replaces everything between the section's heading and its trailing blank lines (subsections
/// included) by `text`, written with the document's line ending.
fn splice_body(doc: &str, range: &SectionRange, text: &str) -> Result<String> {
    let body = normalized_text(doc, text)?;
    let eol = eol_of(doc);
    let lines: Vec<&str> = doc.split_inclusive('\n').collect();
    let heading_idx = range.heading_line - 1;
    let tail = section_tail(&lines, range);
    let mut out = lines[..=heading_idx].concat();
    if !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(eol);
    out.push_str(&body);
    out.push_str(eol);
    if lines.get(tail).is_some_and(|next| !next.trim().is_empty()) {
        out.push_str(eol);
    }
    out.push_str(&lines[tail..].concat());
    Ok(out)
}

/// What a write puts into a section, for the refusal that names it.
struct Written<'a> {
    /// The section's heading as written (`"## Now"`).
    section: &'a str,
    /// What the text is to the section, as the refusal says it (`"new body of section"`).
    what: &'a str,
    /// The caller's text.
    text: &'a str,
}

/// The headings of `headings` outside lines `line..=end_line`, as `(level, text)`.
fn headings_outside(headings: &[HeadingInfo], line: usize, end_line: usize) -> Vec<(usize, &str)> {
    headings
        .iter()
        .filter(|h| h.line < line || h.line > end_line)
        .map(|h| (h.level, h.text.as_str()))
        .collect()
}

/// [`check_whole`] for a write to the existing section `range` of `doc`.
fn keep_whole(
    doc: &str,
    content: &str,
    range: &SectionRange,
    what: &str,
    text: &str,
) -> Result<()> {
    let headings = parse_all_headings(doc);
    let before = headings_outside(&headings, range.heading_line, range.end_line);
    let written = Written {
        section: &range.heading_text,
        what,
        text,
    };
    // The section keeps its extent, grown or shrunk by exactly the lines the write changed.
    let expected_end =
        (range.end_line + content.lines().count()).saturating_sub(doc.lines().count());
    check_whole(
        doc,
        content,
        range.heading_line,
        range.level,
        expected_end,
        &before,
        &written,
    )?;
    Ok(())
}

/// Refuses the write of `doc` into `content` unless the section stays whole. What that takes
/// depends on the fence balance of the whole topic before and after the write (the rule of
/// `parse_all_headings`: fences count only when they balance over the whole topic):
///
/// - Balanced before, unbalanced after: refused. A fence the write leaves open makes every fence
///   line of the topic read as text, so fenced headings anywhere would become headings.
/// - Unbalanced before, balanced after: refused. Read unbalanced, the topic does not show which
///   fence is the stray one, so no section write can tell what balancing it turns into code; a
///   real heading elsewhere can become code inside another section. The remedy is a whole-topic
///   `write`.
/// - The balance stays: the heading on `heading_line` is still a level-`level` heading, the
///   headings outside its new extent are `before`, the ones outside it in `doc` (all of `doc`'s
///   for a section the write creates), and the section ends on `expected_end`, its old end plus
///   the lines the write added (the end of `content` for a created section). The first two cover
///   a heading of the section's level or shallower on any line of the text outside a fence, and a
///   fence change that hides or exposes headings outside the section. The extent covers a fence
///   change that hides one heading and exposes a twin with the same level and text, which the
///   comparison by level and text cannot see.
///
/// Returns the section's last line in `content`.
fn check_whole(
    doc: &str,
    content: &str,
    heading_line: usize,
    level: usize,
    expected_end: usize,
    before: &[(usize, &str)],
    written: &Written<'_>,
) -> Result<usize> {
    let was = fences_balanced(doc.lines());
    let is = fences_balanced(content.lines());
    if was && !is {
        return Err(unclosed_refusal(written));
    }
    if !was && is {
        let act = format!("the {} {:?}", written.what, written.section);
        return Err(balancing_refusal(doc, &act, true));
    }
    let headings = parse_all_headings(content);
    let whole = headings
        .iter()
        .find(|h| h.line == heading_line && h.level == level)
        .filter(|h| headings_outside(&headings, h.line, h.end_line) == before);
    let Some(section) = whole else {
        return Err(split_refusal(
            doc,
            (content, &headings),
            (heading_line, level, expected_end),
            is,
            written,
        ));
    };
    if section.end_line != expected_end {
        return Err(extent_refusal(
            doc,
            content,
            level,
            (expected_end, section.end_line),
            written,
        ));
    }
    Ok(section.end_line)
}

/// The 1-based line of `doc`'s own unclosed fence, `0` when its fences balance.
fn open_fence_line(doc: &str) -> usize {
    unclosed_fence_line(doc.lines()).map_or(0, |i| i + 1)
}

/// How a document whose own fences do not balance gets them fixed: a write of the whole topic, or
/// a box edit, which replaces its `old_string` anywhere in the entry's body (`box_edit`), up to the
/// whole of it. One sentence serves both stores, because the section functions never see which one
/// holds the document.
const FIX_THE_FENCES: &str = "fix the fences of the whole document: read it, close or remove the \
     stray fence, and write it back, a topic whole with memory(action=\"write\"), a box entry with \
     memory(action=\"edit\", box=...), whose old_string may be any passage of the entry, the stray \
     fence line included";

/// The refusal of a change that would balance a document whose own fences do not balance: `act`
/// says what would balance them (`"the text added to section \"## Now\""`, `"dropping section …"`),
/// `with_text` whether that change writes text, whose fence lines then read as text too.
fn balancing_refusal(doc: &str, act: &str, with_text: bool) -> anyhow::Error {
    let open = open_fence_line(doc);
    let included = if with_text {
        ", those of the text included"
    } else {
        ""
    };
    refuse(
        format!(
            "the document's own code fences do not balance (the fence opened on its line {open} is \
             never closed), so every fence line in it reads as text{included}; {act} would balance \
             them, and the document does not show which fence is the stray one, so balancing them \
             could turn a heading elsewhere into code"
        ),
        format!(
            "{FIX_THE_FENCES}; until then a write that leaves the fences unbalanced and changes no \
             heading outside its section is accepted, for example a topic `add` of plain text"
        ),
    )
}

/// After the section in `content` would end elsewhere than `ends.0` (the old end plus the
/// written lines, as a line of `content`), on `ends.1`: the refusal names the heading of `doc`
/// the section would absorb, or the line it would end on early. Reached only when the balance
/// stays and the headings outside compare equal, so only in a balanced document: read unbalanced,
/// every fence line is text before and after, and the extent follows from the headings.
fn extent_refusal(
    doc: &str,
    content: &str,
    level: usize,
    (expected_end, new_end): (usize, usize),
    written: &Written<'_>,
) -> anyhow::Error {
    let Written { section, what, .. } = written;
    // Lines after the section move by `added`; map the new extent back onto `doc`.
    let added = content.lines().count() as isize - doc.lines().count() as isize;
    let old_end = expected_end as isize - added;
    let taken_to = new_end as isize - added;
    let absorbed = parse_all_headings(doc).into_iter().find(|h| {
        let line = h.line as isize;
        h.level <= level && line > old_end && line <= taken_to
    });
    let effect = match absorbed {
        Some(h) => format!(
            "the section would absorb the heading `{}` on line {}",
            h.text.trim_end(),
            h.line
        ),
        None => format!(
            "the section would end on line {new_end} of the result instead of line {expected_end}"
        ),
    };
    refuse(
        format!("the {what} {section:?} changes which lines of the document are code, so {effect}"),
        FENCE_PAIRS,
    )
}

/// The refusal of a write that leaves open a code fence in a document whose fences balanced. Either
/// the text opens a fence it does not close itself, or, when its own fence lines are balanced or it
/// has none, the write adds or removes fence lines so that the document's fence lines pair
/// differently: an edit that removes one line of a pair, or a matching block written inside a
/// fence of the document, which pairs with that fence.
fn unclosed_refusal(written: &Written<'_>) -> anyhow::Error {
    let Written {
        section,
        what,
        text,
    } = written;
    let lines: Vec<&str> = text.lines().collect();
    match unclosed_fence_line(lines.iter().copied()) {
        Some(i) => refuse(
            format!(
                "the {what} {section:?} has a code fence line on its line {} ({}) with no partner \
                 in the text, so the document's fences would no longer balance and every fence line in \
                 it would read as text",
                i + 1,
                lines[i].trim_end()
            ),
            "give the fence line a partner in the text (a matching fence line: the same character, \
             at least as long), or remove it",
        ),
        None => refuse(
            format!(
                "the {what} {section:?} adds or removes fence lines, so the document's fence lines \
                 pair differently: its fences would no longer balance and every fence line in it \
                 would read as text"
            ),
            FENCE_PAIRS,
        ),
    }
}

/// The message and hint for a line of the text that is a heading ending the section.
fn heading_refusal(
    written: &Written<'_>,
    level: usize,
    at: (usize, usize, &str),
) -> (String, String) {
    let Written { section, what, .. } = written;
    match at {
        (0, found, _) => (
            format!(
                "the {what} {section:?} opens with a level-{found} heading, which would split the \
                 section"
            ),
            "start the body with text, or with a deeper heading".to_string(),
        ),
        (i, found, line) => {
            let n = i + 1;
            let name = line.trim_start_matches('#').trim();
            let deeper = if level < 6 {
                format!(" or a deeper heading (`{} {name}`)", "#".repeat(level + 1))
            } else {
                String::new()
            };
            (
                format!(
                    "the {what} {section:?} holds a level-{found} heading on its line {n} \
                     (`{line}`), which would split the section"
                ),
                format!(
                    "make line {n} of the text plain text{deeper}; to add a section beside this \
                     one, `add` it under its own subject"
                ),
            )
        }
    }
}

/// The refusal of a write that would not keep its level-`level` section, whose heading is on
/// `heading_line`, whole, in a document whose fence balance (`balanced`) the write keeps;
/// `content` is the written document, `headings` its headings, and `expected_end` the line the
/// section would end on if it stayed whole. It names, in this order:
///
/// - an edit of the section's own heading line (`## S` to `### S`): the heading on `heading_line`
///   is no longer a level-`level` heading, and the lines above the text are not touched;
/// - the first heading of the result inside the section's extent, of its level or shallower, which
///   would split it. When a line of the text is that heading, the refusal names the line of the
///   text (in a document whose own fences do not balance it also names the fence left open and
///   says that the text's fence lines read as text for that reason). When no line of the text is
///   (an edit that joins its text to the lines around it can make one), it names the line of the
///   result;
/// - otherwise a fence change: with no such heading and the section's heading in place, the
///   headings outside change only when a fence line the write adds or removes makes lines of a
///   balanced document code or text. In an unbalanced document every fence line reads as text
///   before and after, so there only a heading inside the extent, or the edited heading line,
///   changes them.
fn split_refusal(
    doc: &str,
    (content, headings): (&str, &[HeadingInfo]),
    (heading_line, level, expected_end): (usize, usize, usize),
    balanced: bool,
    written: &Written<'_>,
) -> anyhow::Error {
    let Written { section, what, .. } = written;
    if !headings
        .iter()
        .any(|h| h.line == heading_line && h.level == level)
    {
        return refuse(
            format!(
                "the {what} {section:?} changes the section's own heading on line {heading_line}: \
                 it would no longer be the level-{level} heading of this section"
            ),
            "leave the heading line out of `old_string`; to change a section's level, `drop` it \
             and `add` it under the new subject",
        );
    }
    let splitter = headings
        .iter()
        .find(|h| h.line > heading_line && h.line <= expected_end && h.level <= level);
    if let Some(h) = splitter {
        let line = content
            .lines()
            .nth(h.line - 1)
            .unwrap_or_default()
            .trim_end();
        let in_text = written
            .text
            .lines()
            .position(|t| t.trim_end() == line)
            .map(|i| (i, h.level, line));
        let (message, hint) = match in_text {
            Some(at) => heading_refusal(written, level, at),
            None => joined_heading_refusal(written, level, (h.level, h.line, line)),
        };
        if balanced {
            return refuse(message, hint);
        }
        let open = open_fence_line(doc);
        return refuse(
            format!(
                "the document's own code fences do not balance (the fence opened on its line \
                 {open} is never closed), so every fence line in it, those of the text included, \
                 reads as text: {message}"
            ),
            format!(
                "{hint}; or fix the fence opened on line {open} of the document first: \
                 {FIX_THE_FENCES}"
            ),
        );
    }
    refuse(
        format!(
            "the {what} {section:?} changes the headings outside the section: a fence line it adds \
             or removes makes lines of the document code or text, so headings there would appear \
             or vanish"
        ),
        FENCE_PAIRS,
    )
}

/// The message and hint for a heading of the result that no line of the text is: the text joins
/// the lines around it into a heading on `line` of the result.
fn joined_heading_refusal(
    written: &Written<'_>,
    level: usize,
    (found, number, line): (usize, usize, &str),
) -> (String, String) {
    let Written { section, what, .. } = written;
    let deeper = if level < 6 {
        let name = line.trim_start_matches('#').trim();
        format!(" or a deeper heading (`{} {name}`)", "#".repeat(level + 1))
    } else {
        String::new()
    };
    (
        format!(
            "the {what} {section:?} leaves a level-{found} heading on line {number} of the result \
             (`{line}`), which would split the section: the text joins the lines around it into \
             that heading"
        ),
        format!(
            "keep the text from forming that line: make it plain text{deeper}; to add a section \
             beside this one, `add` it under its own subject"
        ),
    )
}

/// The remedy for a write whose fence lines would pair with the document's differently.
const FENCE_PAIRS: &str =
    "keep the fence lines of a block together: remove or keep both lines of a \
     pair, and do not add or remove a single one; inside a fence, fence the text with the other \
     character (`~~~` inside a backtick fence, backticks inside a `~~~` one) or with runs shorter \
     than the fence's own";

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
fn change(doc: &str, content: String, range: &SectionRange, touched_text: String) -> SectionChange {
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
        touched_text,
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
            let err = result.unwrap_err();
            let message = err.to_string();
            assert!(
                message.contains("found 2 times (lines 1, 9)"),
                "the refusal names both heading lines: {message}"
            );
            assert!(
                message.contains("rename one of them"),
                "the hint says what to do: {message}"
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
    fn a_subject_that_is_empty_or_spans_lines_is_refused() {
        let doc = "## A\n\nbody\n";
        assert!(append_to_section(doc, "  ", "x").is_err());
        assert!(append_to_section(doc, "A\n## Injected", "x").is_err());
        assert!(append_to_section(doc, "A", " \n ").is_err(), "empty text");
    }

    #[test]
    fn a_bare_subject_at_two_levels_is_refused_naming_every_line_and_a_spelled_one_resolves() {
        // `Parent` is a `##` on line 3 and a `###` on line 7.
        let doc = "# T\n\n## Parent\n\nparent body\n\n### Parent\n\nnested twin\n";
        for result in [
            append_to_section(doc, "Parent", "x"),
            replace_section(doc, "Parent", "x"),
            edit_in_section(doc, "Parent", "parent body", "x"),
            drop_section(doc, "Parent"),
        ] {
            let message = result.unwrap_err().to_string();
            assert!(
                message.contains("found at 2 levels (lines 3, 7)"),
                "names both lines: {message}"
            );
            assert!(
                message.contains("spell the level"),
                "the hint says to spell the level: {message}"
            );
        }
        // Spelled, each resolves to its own level.
        let change = append_to_section(doc, "### Parent", "added").unwrap();
        assert_eq!(
            change.content,
            "# T\n\n## Parent\n\nparent body\n\n### Parent\n\nnested twin\n\nadded\n"
        );
        let change = edit_in_section(doc, "## Parent", "parent body", "changed").unwrap();
        assert!(change.content.contains("changed"));
    }

    #[test]
    fn a_bare_subject_never_binds_the_document_title() {
        let doc = "# Catalog SQL & Migration Hazards\n\nintro\n\n## Real\n\nbody\n";
        let subject = "Catalog SQL & Migration Hazards";
        for result in [
            append_to_section(doc, subject, "x"),
            replace_section(doc, subject, "x"),
            edit_in_section(doc, subject, "intro", "x"),
            drop_section(doc, subject),
        ] {
            let err = result.unwrap_err();
            let message = err.to_string();
            assert!(
                message.contains("document title, not a section; choose another name"),
                "says it is the title and offers no spelling: {message}"
            );
            assert!(
                !message.contains("`# "),
                "the hint must not offer a `#` spelling that binds the title: {message}"
            );
        }
    }

    #[test]
    fn a_subject_spelled_with_one_hash_is_refused_for_every_verb() {
        let doc = "# Title\n\nintro\n\n## Real\n\nbody\n";
        for subject in ["# Title", "# Real", "# Nothing"] {
            for result in [
                append_to_section(doc, subject, "x"),
                replace_section(doc, subject, "x"),
                edit_in_section(doc, subject, "intro", "x"),
                drop_section(doc, subject),
            ] {
                let message = result.unwrap_err().to_string();
                assert!(
                    message.contains("is the document title, not a section")
                        && message.contains("spell a section with `##` or deeper"),
                    "subject {subject:?}: {message}"
                );
            }
        }
    }

    #[test]
    fn a_title_and_a_section_with_the_same_name_resolve_to_the_section() {
        let doc = "# Notes\n\nintro\n\n## Notes\n\nsection body\n\n## Other\n\nx\n";
        let change = append_to_section(doc, "Notes", "added").unwrap();
        assert_eq!(
            change.content,
            "# Notes\n\nintro\n\n## Notes\n\nsection body\n\nadded\n\n## Other\n\nx\n"
        );
        let change = replace_section(doc, "Notes", "fresh").unwrap();
        assert_eq!(
            change.content,
            "# Notes\n\nintro\n\n## Notes\n\nfresh\n\n## Other\n\nx\n"
        );
        let change = drop_section(doc, "Notes").unwrap();
        assert_eq!(change.content, "# Notes\n\nintro\n\n## Other\n\nx\n");
        // The title does not count as a second level: `## Notes` + `### Notes` still refuses.
        let doc = "# Notes\n\n## Notes\n\na\n\n### Notes\n\nb\n";
        let message = drop_section(doc, "Notes").unwrap_err().to_string();
        assert!(
            message.contains("found at 2 levels (lines 3, 7)"),
            "{message}"
        );
    }

    #[test]
    fn a_spelled_subject_named_like_the_title_creates_the_section() {
        let doc = "# Catalog\n\nintro\n\n## Other\n\nx\n";
        let change = append_to_section(doc, "## Catalog", "added").unwrap();
        assert_eq!(change.content, format!("{doc}\n## Catalog\n\nadded\n"));
        let change = replace_section(doc, "### Catalog", "fresh").unwrap();
        assert_eq!(change.content, format!("{doc}\n### Catalog\n\nfresh\n"));
        // A bare subject still never binds the title, and is still refused as the title.
        let message = append_to_section(doc, "Catalog", "x")
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("is the document title, not a section"),
            "{message}"
        );
    }

    #[test]
    fn a_name_that_exists_only_as_a_subsection_is_refused_for_add_and_drop() {
        // `Notes` is a `###` on line 5; the topic's sections are `##`.
        let doc = "## A\n\nx\n\n### Notes\n\nn\n";
        for result in [
            append_to_section(doc, "Notes", "more"),
            replace_section(doc, "Notes", "more"),
            drop_section(doc, "Notes"),
        ] {
            let err = result.unwrap_err();
            let message = err.to_string();
            assert!(
                message.contains("level-3 heading (line 5)"),
                "names the line: {message}"
            );
            assert!(
                message.contains("`### Notes`"),
                "the hint spells the level: {message}"
            );
        }
        // Spelled, the subsection is addressable.
        let change = drop_section(doc, "### Notes").unwrap();
        assert!(!change.content.contains("Notes") && change.content.starts_with("## A\n\nx\n"));
    }

    #[test]
    fn a_heading_with_inline_formatting_is_matched_by_the_plain_subject() {
        let doc = "## `symbols(path)` Routes to **LSP**\n\nbody\n\n## Other\n\nx\n";
        let change = append_to_section(doc, "symbols(path) routes to LSP", "more").unwrap();
        assert_eq!(
            change.content,
            "## `symbols(path)` Routes to **LSP**\n\nbody\n\nmore\n\n## Other\n\nx\n",
            "the existing section grew; no near-duplicate was created"
        );
        let change = replace_section(doc, "symbols(path) routes to LSP", "fresh").unwrap();
        assert_eq!(change.content.matches("Routes to").count(), 1);
    }

    #[test]
    fn a_hash_sectioned_document_keeps_its_level_when_a_section_is_created() {
        let doc = "# T\n\n### A\n\nx\n";
        let change = append_to_section(doc, "B", "fact").unwrap();
        assert_eq!(change.content, format!("{doc}\n### B\n\nfact\n"));
        assert_eq!(change.new_section, "### B\n\nfact\n");
        let change = replace_section(doc, "B", "state").unwrap();
        assert_eq!(change.content, format!("{doc}\n### B\n\nstate\n"));
        // A document with no section heading starts its sections at `##`.
        let change = append_to_section("# T\n\nintro\n", "B", "fact").unwrap();
        assert_eq!(change.content, "# T\n\nintro\n\n## B\n\nfact\n");
    }

    #[test]
    fn a_leading_hash_that_is_not_a_marker_is_part_of_the_name() {
        let doc = "## #1 priority\n\nship it\n\n## Other\n\nx\n";
        let change = edit_in_section(doc, "#1 priority", "ship it", "ship it now").unwrap();
        assert_eq!(
            change.content,
            "## #1 priority\n\nship it now\n\n## Other\n\nx\n"
        );
    }

    #[test]
    fn crlf_documents_stay_crlf_for_append_replace_drop_and_create() {
        let doc = "# T\r\n\r\n## A\r\n\r\nold\r\n\r\n## B\r\n\r\nbeta\r\n";
        let no_lone_lf = |s: &str| !s.replace("\r\n", "").contains('\n');

        let appended = append_to_section(doc, "A", "new").unwrap();
        assert_eq!(
            appended.content,
            "# T\r\n\r\n## A\r\n\r\nold\r\n\r\nnew\r\n\r\n## B\r\n\r\nbeta\r\n"
        );
        assert!(
            no_lone_lf(&appended.new_section),
            "{:?}",
            appended.new_section
        );

        let replaced = replace_section(doc, "A", "fresh\nsecond line").unwrap();
        assert_eq!(
            replaced.content,
            "# T\r\n\r\n## A\r\n\r\nfresh\r\nsecond line\r\n\r\n## B\r\n\r\nbeta\r\n"
        );
        assert_eq!(
            replaced.new_section,
            "## A\r\n\r\nfresh\r\nsecond line\r\n\r\n"
        );

        let dropped = drop_section(doc, "A").unwrap();
        assert_eq!(dropped.content, "# T\r\n\r\n## B\r\n\r\nbeta\r\n");
        assert!(
            no_lone_lf(&dropped.old_section),
            "{:?}",
            dropped.old_section
        );

        let created = append_to_section(doc, "C", "gamma").unwrap();
        assert_eq!(created.content, format!("{doc}\r\n## C\r\n\r\ngamma\r\n"));
        assert_eq!(created.new_section, "## C\r\n\r\ngamma\r\n");

        let replaced_last = replace_section(doc, "B", "fresh").unwrap();
        assert_eq!(
            replaced_last.content,
            "# T\r\n\r\n## A\r\n\r\nold\r\n\r\n## B\r\n\r\nfresh\r\n"
        );
    }

    #[test]
    fn input_mistakes_are_recoverable_errors_that_carry_a_hint() {
        let doc = "## A\n\nbody\n";
        let hint_of = |result: Result<SectionChange>| -> String {
            let err = result.unwrap_err();
            let recoverable = err
                .downcast_ref::<RecoverableError>()
                .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
            recoverable.hint().expect("a hint").to_string()
        };
        assert!(hint_of(append_to_section(doc, "  ", "x")).contains("pass the name"));
        assert!(hint_of(append_to_section(doc, "A\nB", "x")).contains("one line"));
        assert!(hint_of(append_to_section(doc, "A", " \n ")).contains("pass the text"));
        assert!(
            hint_of(replace_section(doc, "A", "## A\n\nbody")).contains("start the body with text")
        );
        assert!(hint_of(drop_section(doc, "Nope")).contains("`add` creates the section"));
        assert!(
            hint_of(drop_section("no headings here\n", "Nope")).contains("no headings"),
            "a document without headings says so"
        );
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
    /// An unclosed backtick fence before `S` makes the whole document's fences unbalanced, so every
    /// fence line is plain text and `## fake` (between two `~~~` lines inside `S`) is a heading. The
    /// span `drop` reports and the span it removes come from that one reading.
    #[test]
    fn drop_reports_exactly_the_removed_span_when_a_fence_before_the_section_is_unclosed() {
        let doc = "# T\n\n## A\n\n```\n\n## S\n\nbody\n\n~~~\n## fake\n~~~\n\n## Next\n\nn\n";
        let change = drop_section(doc, "S").unwrap();
        assert_eq!(change.old_section, "## S\n\nbody\n\n~~~\n");
        assert_eq!(
            change.content,
            doc.replacen(&change.old_section, "", 1),
            "the engine removed exactly the span reported as old_section"
        );
    }
    const NOW_DOC: &str = "# T\n\n## Now\n\nold\n\n## Other\n\nkeep\n";

    /// The refusal a write that would split its section must be: recoverable, naming the
    /// offending line of the text, with a hint.
    fn split_refusal(result: Result<SectionChange>, line: &str) -> String {
        let err = result.expect_err("the write must be refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
        assert!(
            refusal.message.contains("would split the section") && refusal.message.contains(line),
            "the refusal names the heading line `{line}`: {refusal}"
        );
        assert!(refusal.hint().is_some(), "{refusal}");
        refusal.to_string()
    }

    #[test]
    fn append_to_an_existing_section_refuses_text_with_a_same_level_heading_on_any_line() {
        split_refusal(
            append_to_section(NOW_DOC, "Now", "para\n\n## Injected2\n\nmore"),
            "## Injected2",
        );
        // Shallower than the section is refused too.
        split_refusal(
            append_to_section(NOW_DOC, "Now", "para\n\n# Top\n\nmore"),
            "# Top",
        );
    }

    #[test]
    fn add_of_a_missing_section_refuses_text_with_a_heading_at_its_level() {
        for result in [
            append_to_section(NOW_DOC, "New", "x\n\n## Y\n\nz"),
            replace_section(NOW_DOC, "New", "x\n\n## Y\n\nz"),
        ] {
            split_refusal(result, "## Y");
        }
        // The created section's level is the level of its heading: `### New` takes `### Y` as a
        // sibling, and a `####` inside it is fine.
        split_refusal(append_to_section(NOW_DOC, "### New", "x\n\n### Y"), "### Y");
        let created = append_to_section(NOW_DOC, "### New", "x\n\n#### Y\n\nz").unwrap();
        assert_eq!(created.new_section, "### New\n\nx\n\n#### Y\n\nz\n");
    }

    #[test]
    fn replace_refuses_a_same_level_or_shallower_heading_on_a_later_line() {
        split_refusal(
            replace_section(NOW_DOC, "Now", "first line\n\n## Injected\n\ntail"),
            "## Injected",
        );
        let deep = "# T\n\n## Goal\n\ng\n\n### Now\n\nstate\n";
        split_refusal(
            replace_section(deep, "### Now", "fresh\n\n## Shallower\n\nx"),
            "## Shallower",
        );
        // A deeper heading is part of the section, and new_section holds all of the text.
        let change = replace_section(NOW_DOC, "Now", "first\n\n### Sub\n\ntail").unwrap();
        assert_eq!(change.new_section, "## Now\n\nfirst\n\n### Sub\n\ntail\n\n");
    }

    #[test]
    fn edit_refuses_a_new_string_with_a_same_level_heading() {
        split_refusal(
            edit_in_section(NOW_DOC, "Now", "old", "new\n\n## Injected3\n\nz"),
            "## Injected3",
        );
        // An edit that keeps a deeper heading is fine.
        let doc = "# T\n\n## Now\n\nold\n\n### Sub\n\ns\n\n## Other\n\nkeep\n";
        let change = edit_in_section(doc, "Now", "old", "new").unwrap();
        assert_eq!(change.new_section, "## Now\n\nnew\n\n### Sub\n\ns\n\n");
    }

    #[test]
    fn a_heading_inside_a_closed_fence_in_the_text_is_accepted() {
        let text = "a\n\n```\n## code comment\n```";
        let change = replace_section(NOW_DOC, "Now", text).unwrap();
        assert_eq!(change.new_section, format!("## Now\n\n{text}\n\n"));
        let change = append_to_section(NOW_DOC, "Now", text).unwrap();
        assert!(change.new_section.ends_with(&format!("{text}\n\n")));
    }

    /// A write that moves the topic from balanced fences to unbalanced ones is refused on every
    /// path, even when no heading would change: an unclosed fence makes every fence line of the
    /// topic read as text. The refusal names the text's fence line and a remedy that exists.
    #[test]
    fn a_text_that_leaves_a_fence_open_is_refused_on_every_path() {
        let fenced = "# T\n\n## Now\n\nold\n\n## Other\n\n```\n## fenced\n```\n";
        for doc in [NOW_DOC, fenced] {
            for result in [
                append_to_section(doc, "Now", "x\n\n```\nunclosed"),
                replace_section(doc, "Now", "x\n\n```\nunclosed"),
                edit_in_section(doc, "Now", "old", "x\n\n```\nold"),
                append_to_section(doc, "New", "x\n\n```\nunclosed"),
                replace_section(doc, "New", "x\n\n```\nunclosed"),
            ] {
                let err = result.expect_err("an unclosed fence must be refused");
                let refusal = err
                    .downcast_ref::<RecoverableError>()
                    .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
                assert!(
                    refusal.message.contains(
                        "code fence line on its line 3 (```) with no partner in the text"
                    ),
                    "{refusal}"
                );
                let hint = refusal.hint().unwrap_or_default();
                assert!(
                    hint.contains("a partner in the text") && hint.contains("or remove it"),
                    "{refusal}"
                );
            }
        }
    }

    /// The refusal of a write (or drop) that would balance a document whose own fences do not: it
    /// names the unclosed fence line, the remedy for a topic and for a box entry, and what is still
    /// accepted.
    fn balancing_refusal(result: Result<SectionChange>, open_line: usize) {
        let err = result.expect_err("a write that balances the document's fences must be refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
        assert!(
            refusal.message.contains(&format!(
                "the document's own code fences do not balance (the fence opened on its line \
                 {open_line} is never closed)"
            )) && refusal.message.contains("would balance them"),
            "{refusal}"
        );
        let hint = refusal.hint().unwrap_or_default();
        assert!(
            hint.contains("memory(action=\"write\")")
                && hint.contains("memory(action=\"edit\", box=")
                && hint.contains("changes no heading outside its section is accepted"),
            "{refusal}"
        );
    }

    /// The topic's fences do not balance (a stray fence in `Now` on line 5), so `## fenced` in
    /// `Other` reads as a heading, and which fence is the stray one cannot be told. Every section
    /// write that would balance the fences is refused, the natural repairs of `Now` included, and so
    /// is the `drop` of `Now`: it removes the stray fence, which would turn `## fenced` into code.
    #[test]
    fn a_section_write_that_would_balance_the_topics_fences_is_refused() {
        let doc = "# T\n\n## Now\n\n```\nstray\n\n## Other\n\n~~~\n## fenced\n~~~\n";
        balancing_refusal(replace_section(doc, "Now", "clean"), 5);
        balancing_refusal(edit_in_section(doc, "Now", "```\n", ""), 5);
        balancing_refusal(append_to_section(doc, "Now", "```"), 5);
        balancing_refusal(append_to_section(doc, "New", "```"), 5);
        balancing_refusal(drop_section(doc, "Now"), 5);
    }

    /// A drop on a balanced topic keeps the balance, so a fenced `## x` inside the dropped section
    /// goes with it; a drop that leaves an unbalanced topic unbalanced is accepted, and in both the
    /// reported span is the removed one.
    #[test]
    fn a_drop_that_keeps_the_fence_balance_is_accepted() {
        let balanced = "# T\n\n## A\n\n```\n## x\n```\n\n## B\n\nb\n";
        let dropped = drop_section(balanced, "A").unwrap();
        assert_eq!(dropped.content, "# T\n\n## B\n\nb\n");
        assert_eq!(
            dropped.content,
            balanced.replacen(&dropped.old_section, "", 1)
        );

        // The dropped section holds a balanced block; the stray fence is in `B`.
        let open = "# T\n\n## A\n\n```\nblock\n```\n\n## B\n\n```\nstray\n\n## C\n\nc\n";
        let dropped = drop_section(open, "A").unwrap();
        assert_eq!(dropped.content, "# T\n\n## B\n\n```\nstray\n\n## C\n\nc\n");
        assert_eq!(dropped.content, open.replacen(&dropped.old_section, "", 1));
        let names: Vec<String> = parse_all_headings(&dropped.content)
            .into_iter()
            .map(|h| h.text)
            .collect();
        assert_eq!(names, ["# T", "## B", "## C"], "no heading is lost");
    }

    /// An edit that removes one fence line of a block and writes none moves a balanced topic to
    /// unbalanced; the refusal says the fence lines pair differently, not that the text has any.
    #[test]
    fn an_edit_that_removes_one_fence_line_of_a_block_is_refused() {
        let doc = "# T\n\n## S\n\n```\ncode\n```\n\n## U\n\nu\n";
        for (old, new) in [("code\n```", "code"), ("```\ncode", "code")] {
            let err = edit_in_section(doc, "S", old, new).unwrap_err();
            let refusal = err
                .downcast_ref::<RecoverableError>()
                .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
            assert!(
                refusal.message.contains(
                    "adds or removes fence lines, so the document's fence lines pair differently"
                ),
                "{old:?}: {refusal}"
            );
            assert!(
                refusal
                    .hint()
                    .is_some_and(|h| h.contains("remove or keep both lines of a pair")),
                "{old:?}: {refusal}"
            );
        }
    }

    /// An edit of the section's own heading line (`## S` to `### S`) involves no fence; the refusal
    /// says the section's heading changes, in a balanced topic and in an unbalanced one.
    #[test]
    fn an_edit_that_demotes_the_sections_heading_is_refused_naming_the_heading() {
        for doc in [
            "# T\n\n## S\n\nbody\n\n## U\n\nu\n",
            "# T\n\n## S\n\n```\nbody\n\n## U\n\nu\n",
        ] {
            let err = edit_in_section(doc, "S", "## S", "### S").unwrap_err();
            let refusal = err
                .downcast_ref::<RecoverableError>()
                .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
            assert!(
                refusal
                    .message
                    .contains("changes the section's own heading on line 3"),
                "{doc:?}: {refusal}"
            );
            assert!(!refusal.message.contains("fence"), "{doc:?}: {refusal}");
        }
    }

    /// The re-review's cases: a repair that looks local balances the topic with a fence elsewhere
    /// and hides a real sibling inside another sibling (`## Other` inside `## code`, `## Z` inside
    /// `## Y`); and an edit that removes the stray fence from the section that holds it. All three
    /// balance the topic, so all three are refused.
    #[test]
    fn a_repair_that_would_hide_a_sibling_inside_another_is_refused() {
        let doc = "# T\n\n## Now\n\n```\n## code\n```\n\n## Other\n\n```\nstray\n";
        balancing_refusal(replace_section(doc, "Now", "clean"), 11);
        let xyz = "# T\n\n## X\n\n```\nstray\n\n## Y\n\n```\n\n## Z\n\nz\n\n```\n";
        balancing_refusal(edit_in_section(xyz, "X", "```\n", ""), 16);
        let b3 = "# T\n\n## Now\n\n```\n## code\n```\n\n```\nstray\n\n## Other\n\nk\n";
        balancing_refusal(edit_in_section(b3, "code", "```\nstray", "stray"), 9);
    }

    /// A fence block whose fences match each other, written inside a code fence of the topic,
    /// pairs with that fence instead: the topic's fences would no longer balance. The refusal says
    /// the fence lines pair differently, and its hint names fence lines that do not pair with it.
    #[test]
    fn a_balanced_fence_block_written_inside_a_fence_of_the_topic_is_refused() {
        let doc = "# T\n\n## S\n\n```\ncode\n```\n";
        let err = edit_in_section(doc, "S", "code", "````\nx\n````").unwrap_err();
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
        assert!(
            refusal.message.contains("pair differently")
                && refusal.message.contains("no longer balance"),
            "{refusal}"
        );
        assert!(
            refusal.hint().is_some_and(|h| h.contains("`~~~`")),
            "{refusal}"
        );
    }

    /// In a balanced topic, a `new_string` that closes the section's own fence early turns the
    /// fence's old closer into an opener, which hides `## X` outside the section: the headings
    /// outside differ, and the refusal names the fence change.
    #[test]
    fn closing_a_fence_early_that_hides_a_heading_outside_is_refused() {
        let doc = "# T\n\n## S\n\n```\nx\n```\n\n## X\n\n``` y\n```\n";
        let err = edit_in_section(doc, "S", "x", "x\n```").unwrap_err();
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
        assert!(
            refusal.message.contains(
                "changes the headings outside the section: a fence line it adds or removes"
            ),
            "{refusal}"
        );
    }

    /// The headings outside a section are compared by level and text, so a fence change that hides
    /// one `## X` and exposes another passes that comparison. The extent check catches it: here the
    /// section would absorb the real `## X` on line 9. The old closer on line 7 opens a fence that
    /// hides `## X` (line 9) and closes on line 11, where `## X` on line 12 is exposed.
    #[test]
    fn a_fence_change_that_swaps_a_heading_for_its_twin_is_refused_by_the_extent() {
        let doc = "# T\n\n## S\n\n```\nx\n```\n\n## X\n\n```\n## X\n```\n\n``` y\n```\n";
        let err = edit_in_section(doc, "S", "x", "x\n```").unwrap_err();
        assert!(
            err.to_string()
                .contains("so the section would absorb the heading `## X` on line 9"),
            "{err}"
        );
    }
    /// The twin case the other way round: the fenced `## X` on line 7 is exposed inside the
    /// section and the real one on line 10 is hidden, so the section would end early.
    #[test]
    fn a_fence_change_that_ends_the_section_early_on_a_twin_is_refused_by_the_extent() {
        let doc = "# T\n\n## S\n\n```\nx\n## X\n```\n\n## X\n\n``` y\n```\n";
        let err = edit_in_section(doc, "S", "x", "x\n```").unwrap_err();
        assert!(
            err.to_string()
                .contains("so the section would end on line 7 of the result instead of line 10"),
            "{err}"
        );
    }

    #[test]
    fn a_level_6_section_offers_no_deeper_heading() {
        let doc = "# T\n\n###### Deep\n\nx\n";
        let err = append_to_section(doc, "Deep", "a\n\n###### Y").unwrap_err();
        let refusal = err.downcast_ref::<RecoverableError>().unwrap();
        let hint = refusal.hint().unwrap_or_default();
        assert!(
            hint.contains("make line 3 of the text plain text;") && !hint.contains("deeper"),
            "{refusal}"
        );
    }

    /// A text whose fence pairs with a stray fence opened in another section would balance the
    /// topic by turning `## Other` into code, so `Now` would absorb it and a later `now` would
    /// delete it. It balances the topic's fences, so it is refused.
    #[test]
    fn a_text_whose_fence_pairs_with_one_opened_elsewhere_is_refused() {
        let doc = "# T\n\n## Now\n\nold\n\n## Other\n\n```\n\n## Later\n\nl\n";
        balancing_refusal(append_to_section(doc, "Now", "```"), 9);
        balancing_refusal(replace_section(doc, "Now", "x\n\n```"), 9);
        balancing_refusal(edit_in_section(doc, "Now", "old", "old\n\n```"), 9);
        // `drop` writes no text: removing `Now` leaves the stray fence and every other heading.
        let dropped = drop_section(doc, "Now").unwrap();
        assert_eq!(dropped.content, "# T\n\n## Other\n\n```\n\n## Later\n\nl\n");
        assert_eq!(dropped.content, doc.replacen(&dropped.old_section, "", 1));
        let names: Vec<String> = parse_all_headings(&dropped.content)
            .into_iter()
            .map(|h| h.text)
            .collect();
        assert_eq!(names, ["# T", "## Other", "## Later"]);
    }

    /// The extent check accepts a write that grows its section by the lines it adds, a fence
    /// block inside the text included, in a balanced topic and in one whose fences stay
    /// unbalanced.
    #[test]
    fn a_text_with_a_fence_block_grows_its_section_by_its_lines() {
        let block = "a\n\n```\ncode\n## not a heading\n```\n\nb";
        let appended = append_to_section(NOW_DOC, "Now", block).unwrap();
        assert_eq!(
            appended.new_section,
            format!("## Now\n\nold\n\n{block}\n\n")
        );
        assert!(appended.content.ends_with("## Other\n\nkeep\n"));
        let replaced = replace_section(NOW_DOC, "Now", block).unwrap();
        assert_eq!(replaced.new_section, format!("## Now\n\n{block}\n\n"));

        let open = "# T\n\n## Now\n\n```\nstray\n\n## Other\n\nkeep\n";
        let tilde = "a\n\n~~~\nx\n~~~\n\nb";
        let appended = append_to_section(open, "Other", tilde).unwrap();
        assert_eq!(
            appended.new_section,
            format!("## Other\n\nkeep\n\n{tilde}\n")
        );
        let edited = edit_in_section(open, "Other", "keep", &format!("keep\n\n{tilde}")).unwrap();
        assert_eq!(edited.new_section, format!("## Other\n\nkeep\n\n{tilde}\n"));
    }

    /// A write that leaves the topic's fences unbalanced is checked as any other, and its refusal
    /// says why a fence in the text does not count: the topic's own fence on line 5 is never
    /// closed, so every fence line reads as text.
    #[test]
    fn a_refusal_in_a_topic_whose_fences_do_not_balance_names_the_unclosed_fence() {
        let doc = "# T\n\n## Now\n\n```\nstray\n\n## Other\n\nkeep\n";
        let err = append_to_section(doc, "Other", "x\n\n```\n## Y\n```").unwrap_err();
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
        assert!(
            refusal.message.contains("do not balance")
                && refusal.message.contains("line 5")
                && refusal.message.contains("the text included")
                && refusal.message.contains("`## Y`")
                && refusal.message.contains("would split the section"),
            "{refusal}"
        );
        assert!(
            refusal
                .hint()
                .is_some_and(|h| h.contains("line 5 of the document")
                    && h.contains("memory(action=\"write\")")
                    && h.contains("memory(action=\"edit\", box=")),
            "{refusal}"
        );
    }
    /// The message of the refusal that `edit_in_section` gives on `doc`.
    fn edit_refusal(doc: &str, old: &str, new: &str) -> RecoverableError {
        let err = edit_in_section(doc, "S", old, new).expect_err("the edit must be refused");
        err.downcast::<RecoverableError>()
            .unwrap_or_else(|e| panic!("not a RecoverableError: {e:#}"))
    }

    /// A text whose one fence line closes a fence of the document does not open a fence: the
    /// refusal names the line as one with no partner in the text, which is true of both the
    /// closing and the opening case.
    #[test]
    fn a_fence_line_that_closes_a_fence_of_the_document_is_not_said_to_open_one() {
        let refusal = edit_refusal("## S\n\n```\ncode\n```", "code", "code\n```");
        assert!(
            refusal
                .message
                .contains("code fence line on its line 2 (```)")
                && refusal.message.contains("no partner in the text")
                && !refusal.message.contains("opens a code fence"),
            "{refusal}"
        );
    }

    /// An edit that joins its text to the line around it can make a heading no line of the text
    /// is: the refusal names the heading of the result, not a fence change.
    #[test]
    fn an_edit_that_leaves_a_heading_by_joining_lines_names_that_heading_not_a_fence() {
        let refusal = edit_refusal("## S\n\nx## y\n", "x", "");
        assert!(
            refusal.message.contains("level-2 heading")
                && refusal.message.contains("`## y`")
                && refusal.message.contains("line 3")
                && !refusal.message.contains("fence line it adds"),
            "{refusal}"
        );
    }

    /// The first line of the text lands in the middle of a line, so it is no heading: the heading
    /// that splits the section is the next one, and the refusal names it, on its line of the text.
    #[test]
    fn a_text_whose_first_line_lands_mid_line_is_refused_for_the_heading_that_splits() {
        let refusal = edit_refusal("## S\n\na foo\n", "foo", "## x\n## y");
        assert!(
            refusal.message.contains("`## y`")
                && refusal.message.contains("on its line 2")
                && !refusal.message.contains("opens with"),
            "{refusal}"
        );
    }

    /// Turning the section's own heading into a shallower one is a change of that heading, not a
    /// text that opens with a heading; the hint does not call a level change a rename.
    #[test]
    fn promoting_the_sections_own_heading_is_refused_as_a_change_of_that_heading() {
        let refusal = edit_refusal("## S\n\nbody\n", "## S", "# S");
        assert!(
            refusal
                .message
                .contains("changes the section's own heading on line 1")
                && !refusal.message.contains("opens with"),
            "{refusal}"
        );
        let hint = refusal.hint().unwrap_or_default();
        assert!(
            hint.contains("change a section's level") && !hint.contains("rename"),
            "{refusal}"
        );
    }

    /// A heading in the text that is code inside a fence of the document splits nothing.
    #[test]
    fn a_heading_in_the_text_that_is_code_in_a_fence_of_the_document_is_accepted() {
        let doc = "## S\n\n```\nfoo\n```\n\n```\nbar\n```\n";
        let change = edit_in_section(doc, "S", "foo", "foo\n## h").unwrap();
        assert!(change.content.contains("foo\n## h\n```"), "{change:?}");
    }

    #[test]
    fn replace_refuses_a_first_line_heading_shallower_than_the_section() {
        let deep = "# T\n\n## Goal\n\ng\n\n### Now\n\nstate\n";
        let message = split_refusal(replace_section(deep, "### Now", "## Up\n\nx"), "level-2");
        assert!(
            message.contains("opens with a level-2 heading"),
            "{message}"
        );
    }

    #[test]
    fn add_of_a_missing_section_refuses_a_shallower_heading_on_a_later_line() {
        for result in [
            append_to_section(NOW_DOC, "New", "x\n\n# Y\n\nz"),
            replace_section(NOW_DOC, "New", "x\n\n# Y\n\nz"),
        ] {
            split_refusal(result, "`# Y`");
        }
    }

    /// A `## X` on a topic whose sections are `###` would be the new shallowest heading and move the
    /// topic's section level (every bare subject and the `sections=` boundary with it), so it is
    /// refused; `### X` and the bare `X` are created at the topic's level and leave `A` and `B`
    /// addressable.
    #[test]
    fn an_add_spelled_shallower_than_the_topics_sections_is_refused() {
        let doc = "# T\n\n### A\n\na body\n\n### B\n\nb body\n";
        for result in [
            append_to_section(doc, "## X", "x body"),
            replace_section(doc, "## X", "x body"),
        ] {
            let err = result.expect_err("a level-moving add must be refused");
            let refusal = err
                .downcast_ref::<RecoverableError>()
                .unwrap_or_else(|| panic!("not a RecoverableError: {err:#}"));
            assert!(
                refusal.message.contains("level 3") && refusal.message.contains("level-2"),
                "names both levels: {refusal}"
            );
            let hint = refusal.hint().expect("a hint");
            assert!(
                hint.contains("`X`") && hint.contains("`### X`"),
                "the hint names the bare name and the topic's level: {hint}"
            );
        }
        for subject in ["### X", "X"] {
            let change = append_to_section(doc, subject, "x body").unwrap();
            assert_eq!(
                change.content,
                format!("{doc}\n### X\n\nx body\n"),
                "{subject}"
            );
            assert!(append_to_section(&change.content, "A", "more").is_ok());
            assert!(
                crate::memory::filter::filter_sections(&change.content, &["A"]).matched,
                "{subject}"
            );
        }
        // Deeper than the topic's level stays allowed.
        let change = append_to_section(doc, "#### Deep", "d").unwrap();
        assert!(change.content.ends_with("\n#### Deep\n\nd\n"));
    }
}
