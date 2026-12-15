//! Markdown headings and the sections they open: parse every heading, resolve a heading
//! query to a section's line range, and read that section.

use crate::error::RecoverableError;

pub struct SectionResult {
    pub content: String,
    pub line_range: (usize, usize), // 1-indexed, inclusive
    /// The heading actually BOUND, which is not always the one queried — tiers 3-4 of
    /// `resolve_section_range` are fuzzy. A caller that reports the query back to its user
    /// cannot distinguish an exact hit from a substring hit on some other section, which is
    /// how `doc(action="get")` came to echo `body_meta.heading` while `read_file` disclosed
    /// the real bind. Report this, not the request.
    /// docs/issues/2026-09-03-a-bare-heading-query-cannot-reach-the-exact-match-tiers.md
    pub heading_text: String,
    pub breadcrumb: Vec<String>,
    pub siblings: Vec<String>,
    pub format: String,
}

pub fn heading_level(line: &str) -> Option<usize> {
    if !line.starts_with('#') {
        return None;
    }
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some(hashes)
    } else {
        None
    }
}

/// A heading's text with its `#` level marker removed — `"## Index"` → `"Index"`. A string
/// carrying no marker comes back unchanged, which is the whole point: `HeadingInfo::text` is
/// the RAW line (see `parse_all_headings`), so without normalising both sides a caller's bare
/// `Index` can never equal a stored `## Index`. Tiers 1-2 were therefore unreachable for any
/// query written without its markers, leaving such queries to the fuzzy tiers'
/// first-match-wins — which binds whichever EARLIER heading merely contains the word.
///
/// Applied in tier 2 only. Tier 1 still compares raw text, so a caller who passes `## Foo`
/// keeps exact level semantics and `### Foo` cannot answer it. Where both `## Foo` and
/// `### Foo` exist, a bare `Foo` now matches both at tier 2 and raises the duplicate error
/// naming each line, which is the honest answer rather than a silent pick.
/// docs/issues/2026-09-03-a-bare-heading-query-cannot-reach-the-exact-match-tiers.md
fn strip_heading_marker(s: &str) -> &str {
    let trimmed = s.trim_start_matches('#');
    if trimmed.len() == s.len() {
        s
    } else {
        trimmed.trim_start()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadingInfo {
    pub text: String,    // e.g. "## Setup"
    pub level: usize,    // 1-6
    pub line: usize,     // 1-indexed
    pub end_line: usize, // 1-indexed, inclusive
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectionRange {
    pub heading_line: usize,    // 1-indexed
    pub body_start_line: usize, // heading_line + 1
    pub end_line: usize,        // inclusive, last line of section
    pub heading_text: String,   // raw heading text (with formatting)
    pub level: usize,           // 1-6
}

/// A heading query, optionally narrowed to one of several equally-good matches.
///
/// `occurrence` is 1-indexed and exists because two byte-identical headings admit
/// **no** distinguishing query string: `resolve_section_range`'s exact-match tiers
/// return the ambiguity error before the fuzzier prefix/substring tiers ever run, and
/// even those could not separate two equal strings. Without a positional selector such
/// a section is unreachable through every heading-addressed surface — including
/// `doc(update, patch={body_edits})`, which is the *only* edit path a
/// librarian-managed artifact has, so the section becomes permanently uneditable.
/// See `docs/issues/archive/2026-08-27-identical-headings-make-a-section-permanently-unaddressable.md`.
///
/// `&str` converts in, so every caller with nothing to disambiguate keeps passing a
/// bare string and keeps today's behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadingQuery<'a> {
    /// The heading text to match, e.g. `"## Fix"`.
    pub text: &'a str,
    /// 1-indexed selector among matches. `None` keeps the historical contract:
    /// a single match resolves, several are an error.
    pub occurrence: Option<usize>,
}

impl<'a> HeadingQuery<'a> {
    pub fn new(text: &'a str, occurrence: Option<usize>) -> Self {
        Self { text, occurrence }
    }
}

impl<'a> From<&'a str> for HeadingQuery<'a> {
    fn from(text: &'a str) -> Self {
        Self {
            text,
            occurrence: None,
        }
    }
}

impl<'a> From<&'a String> for HeadingQuery<'a> {
    fn from(text: &'a String) -> Self {
        Self {
            text: text.as_str(),
            occurrence: None,
        }
    }
}

/// Parse all markdown headings with their line ranges. No truncation.
/// Skips headings inside fenced code blocks.
pub fn parse_all_headings(content: &str) -> Vec<HeadingInfo> {
    let line_count = content.lines().count();

    // An unclosed code block means the file carries a half-fence (typical during
    // in-flight batch edits whose intermediate new_string contains one). CommonMark
    // would extend that fence to EOF, hiding every heading after it. For an editor
    // tool, that's brittle: `code_lines` treats unbalanced fences as plain text, so
    // the headings stay findable. Bug:
    // docs/issues/archive/2026-05-21-edit-markdown-last-heading-unaddressable.md
    //
    // The balance is a real fence scan, not a parity count — a nested shorter run is
    // content, not a delimiter. See
    // docs/issues/archive/2026-08-11-artifact-nested-fence-closes-outer-fence.md
    let code = crate::util::markdown_fence::code_lines(content.lines());

    let mut raw: Vec<(String, usize, usize)> = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        if code[idx] {
            continue;
        }
        if let Some(level) = heading_level(line) {
            raw.push((line.to_string(), level, idx + 1));
        }
    }
    raw.iter()
        .enumerate()
        .map(|(i, (text, level, line))| {
            let end_line = raw[i + 1..]
                .iter()
                .find(|(_, l, _)| *l <= *level)
                .map(|(_, _, next_line)| next_line - 1)
                .unwrap_or(line_count);
            HeadingInfo {
                text: text.clone(),
                level: *level,
                line: *line,
                end_line,
            }
        })
        .collect()
}

/// Strip inline markdown formatting from a heading string.
/// Removes backtick spans, bold/italic markers, collapses spaces, trims.
pub fn strip_inline_formatting(s: &str) -> String {
    let mut result = s.to_string();
    // Remove backtick spans: `code` → code
    while let Some(start) = result.find('`') {
        let Some(end) = result[start + 1..].find('`') else {
            break;
        };
        let inner = result[start + 1..start + 1 + end].to_string();
        result = format!(
            "{}{}{}",
            &result[..start],
            inner,
            &result[start + 1 + end + 1..]
        );
    }
    // Remove bold/italic: **text** → text, __text__ → text, *text* → text, _text_ → text
    // Order matters: ** before *, __ before _
    for marker in &["**", "__", "*", "_"] {
        while let Some(start) = result.find(marker) {
            if let Some(end) = result[start + marker.len()..].find(marker) {
                let inner = result[start + marker.len()..start + marker.len() + end].to_string();
                result = format!(
                    "{}{}{}",
                    &result[..start],
                    inner,
                    &result[start + marker.len() + end + marker.len()..]
                );
            } else {
                break;
            }
        }
    }
    // Collapse multiple spaces to single, trim
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Resolve a heading query to a precise line range in a markdown document.
/// Uses a 4-tier matching cascade: exact raw → exact stripped → prefix stripped → substring stripped.
///
/// Several matches in an exact tier are an error unless the caller supplies
/// [`HeadingQuery::occurrence`], which selects among them positionally. That selector is
/// the only way to reach either of two byte-identical headings: no query string can
/// separate them, and the fuzzier tiers below never run once an exact tier has matched.
/// The prefix/substring tiers keep their historical first-match-wins contract for an
/// unqualified query — they are fuzzy by design and have never treated several hits as
/// ambiguous.
pub fn resolve_section_range<'a>(
    content: &str,
    query: impl Into<HeadingQuery<'a>>,
) -> Result<SectionRange, RecoverableError> {
    let HeadingQuery {
        text: heading_query,
        occurrence,
    } = query.into();

    let headings = parse_all_headings(content);

    if headings.is_empty() {
        return Err(RecoverableError::with_hint(
            "no headings found in file",
            "The file has no Markdown headings: find the line with grep(pattern, path), then \
             read_file(path, start_line, end_line). A box entry marks its parts with bold labels: \
             `codescout box <key> show <entry> --full` prints it whole",
        ));
    }

    let query_stripped = strip_inline_formatting(heading_query);
    let query_stripped_lower = query_stripped.to_lowercase();

    // Helper to build SectionRange from HeadingInfo
    let make_range = |h: &HeadingInfo| -> SectionRange {
        SectionRange {
            heading_line: h.line,
            body_start_line: h.line + 1,
            end_line: h.end_line,
            heading_text: h.text.clone(),
            level: h.level,
        }
    };

    // Helper to build duplicate error.
    //
    // The `heading_ambiguous` / `occurrences` extras exist because a caller one frame up
    // may only see `Option` -- `.ok()` collapses this error into the same `None` as a
    // genuine miss, and a caller that then reports "missing" states the false one and
    // sends the reader hunting for a heading that is present twice. The discriminant has
    // to ride on the error, not be re-derived from its message text.
    // docs/issues/archive/2026-08-27-artifact-get-reports-a-doubly-defined-heading-as-missing.md
    let dup_error = |indices: &[usize]| -> RecoverableError {
        let lines: Vec<String> = indices
            .iter()
            .map(|&i| headings[i].line.to_string())
            .collect();
        let line_nums: Vec<usize> = indices.iter().map(|&i| headings[i].line).collect();
        RecoverableError::with_hint(
            format!(
                "heading '{}' found {} times (lines {})",
                heading_query,
                indices.len(),
                lines.join(", ")
            ),
            format!(
                "Pass occurrence=N to target one (1-indexed, here 1..={}), or query a heading text unique to the section you mean. Identical headings admit no distinguishing query, so occurrence is the only way to reach either.",
                indices.len()
            ),
        )
        .with_extra("heading_ambiguous", serde_json::json!(true))
        .with_extra("occurrences", serde_json::json!(line_nums))
    };

    // Choose among `indices` (document order), honouring `occurrence`.
    let select = |indices: &[usize]| -> Result<SectionRange, RecoverableError> {
        match occurrence {
            None if indices.len() == 1 => Ok(make_range(&headings[indices[0]])),
            None => Err(dup_error(indices)),
            Some(0) => Err(RecoverableError::with_hint(
                "occurrence is 1-indexed, got 0",
                "Pass occurrence=1 to target the first match.",
            )),
            Some(n) if n <= indices.len() => Ok(make_range(&headings[indices[n - 1]])),
            Some(n) => Err(RecoverableError::with_hint(
                format!(
                    "occurrence {} requested but heading '{}' matches {} time(s)",
                    n,
                    heading_query,
                    indices.len()
                ),
                format!("Valid occurrence values here are 1..={}.", indices.len()),
            )),
        }
    };

    // Tier 1: Exact match (raw)
    let exact_raw: Vec<usize> = headings
        .iter()
        .enumerate()
        .filter(|(_, h)| h.text == heading_query)
        .map(|(i, _)| i)
        .collect();
    if !exact_raw.is_empty() {
        return select(&exact_raw);
    }

    // Tier 2: Exact match (stripped)
    //
    // Both sides pass through `strip_heading_marker` so a bare `Index` reaches this
    // EXACT tier instead of falling through to tier 4's first-match-wins. Tier 1 above
    // still compares raw text, so level semantics survive for a `## Foo` query.
    // docs/issues/2026-09-03-a-bare-heading-query-cannot-reach-the-exact-match-tiers.md
    let exact_stripped: Vec<usize> = headings
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            let h_stripped = strip_inline_formatting(&h.text);
            strip_heading_marker(&h_stripped) == strip_heading_marker(&query_stripped)
        })
        .map(|(i, _)| i)
        .collect();
    if !exact_stripped.is_empty() {
        return select(&exact_stripped);
    }

    // Tier 3: Prefix match (stripped, case-insensitive)
    let prefix_matches: Vec<usize> = headings
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            strip_inline_formatting(&h.text)
                .to_lowercase()
                .starts_with(&query_stripped_lower)
        })
        .map(|(i, _)| i)
        .collect();
    if !prefix_matches.is_empty() {
        return match occurrence {
            None => Ok(make_range(&headings[prefix_matches[0]])),
            Some(_) => select(&prefix_matches),
        };
    }

    // Tier 4: Substring match (stripped, case-insensitive)
    let substring_matches: Vec<usize> = headings
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            strip_inline_formatting(&h.text)
                .to_lowercase()
                .contains(&query_stripped_lower)
        })
        .map(|(i, _)| i)
        .collect();
    if !substring_matches.is_empty() {
        return match occurrence {
            None => Ok(make_range(&headings[substring_matches[0]])),
            Some(_) => select(&substring_matches),
        };
    }

    // No match.
    //
    // The list is windowed, and the window used to be `take(15)` — head-only. That
    // direction is not neutral: a heading-addressed append targets the document's
    // LAST stanza (`append_entry` inserts *before* its anchor), so on a long ledger
    // the one heading the caller needed was the one this list dropped, every time.
    // Measured on `reconnaissance-patterns.md`: 92 headings, anchor at line 4038 of
    // 4100. Keep both ends, and say how many were elided so the gap is legible
    // rather than merely absent.
    // docs/issues/archive/2026-08-27-append-entry-anchor-is-undiscoverable-through-the-surface-its-error-names.md
    const HEAD: usize = 12;
    const TAIL: usize = 3;
    let names: Vec<&str> = headings.iter().map(|h| h.text.as_str()).collect();
    let available = if names.len() > HEAD + TAIL {
        format!(
            "{} … (+{} more) … {}",
            names[..HEAD].join(", "),
            names.len() - HEAD - TAIL,
            names[names.len() - TAIL..].join(", "),
        )
    } else {
        names.join(", ")
    };
    Err(RecoverableError::with_hint(
        format!("heading '{}' not found", heading_query),
        format!("Available headings: {available}"),
    ))
}

pub fn extract_markdown_section<'q, Q: Into<HeadingQuery<'q>>>(
    content: &str,
    heading_query: Q,
) -> Result<SectionResult, RecoverableError> {
    let range = resolve_section_range(content, heading_query)?;
    let all_headings = parse_all_headings(content);

    // Extract content
    let lines: Vec<&str> = content.lines().collect();
    let start = (range.heading_line - 1).min(lines.len());
    let end = range.end_line.min(lines.len());
    let section_content = lines[start..end].join("\n");

    // Build breadcrumb: walk backwards collecting parents (lower level numbers)
    let mut breadcrumb = Vec::new();
    let mut current_level = range.level;
    for h in all_headings.iter().rev() {
        if h.line > range.heading_line {
            continue;
        }
        if h.level < current_level || h.line == range.heading_line {
            breadcrumb.push(h.text.clone());
            current_level = h.level;
        }
    }
    breadcrumb.reverse();

    // Find siblings: same level headings (excluding the matched one)
    let siblings: Vec<String> = all_headings
        .iter()
        .filter(|h| h.level == range.level && h.text != range.heading_text)
        .map(|h| h.text.clone())
        .collect();

    Ok(SectionResult {
        content: section_content,
        line_range: (range.heading_line, range.end_line),
        heading_text: range.heading_text.clone(),
        breadcrumb,
        siblings,
        format: "markdown".to_string(),
    })
}
