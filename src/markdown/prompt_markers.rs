//! The one parser of prompt markers: `<!-- @surface NAME -->`, `<!-- @end -->` and
//! `<!-- @seg NAME -->`.
//!
//! `std` only and no `crate::` path: `build.rs` includes this file with `#[path]`, so the build
//! script and the crate share one parser.
//!
//! A marker is a line whose trimmed text is exactly the marker comment. Prose that quotes the
//! marker shape inline does not match. The match is blind to code fences and to indentation, so
//! a marker alone on its line is a marker wherever it sits; an author quotes an example inline,
//! with other text on its line.
//!
//! A segment runs from the line after its `@seg` marker to the line before the next `@seg`,
//! `@end` or `@surface` marker, or to the end of the text.

use std::borrow::Cow;
use std::fmt;

const SURFACE_PREFIX: &str = "<!-- @surface ";
const SEG_PREFIX: &str = "<!-- @seg ";
const CLOSE_SUFFIX: &str = " -->";
const END_MARKER: &str = "<!-- @end -->";

/// What a line is, when it is a marker.
enum Marker<'a> {
    Surface,
    End,
    Seg(&'a str),
}

/// The body between `prefix` and ` -->`, or `None` when the line is not of that shape.
/// A body that holds another `<!--` is prose quoting the marker, not a marker.
fn body<'a>(trimmed: &'a str, prefix: &str) -> Option<&'a str> {
    let body = trimmed.strip_prefix(prefix)?.strip_suffix(CLOSE_SUFFIX)?;
    (!body.contains("<!--")).then_some(body)
}

fn classify(line: &str) -> Option<Marker<'_>> {
    let trimmed = line.trim();
    if trimmed == END_MARKER {
        Some(Marker::End)
    } else if body(trimmed, SURFACE_PREFIX).is_some() {
        Some(Marker::Surface)
    } else {
        body(trimmed, SEG_PREFIX).map(Marker::Seg)
    }
}

/// `true` when the whole line, trimmed, is a `@surface NAME`, `@end` or `@seg NAME` marker.
pub fn is_marker_line(line: &str) -> bool {
    classify(line).is_some()
}

/// `true` when the whole line, trimmed, is a `<!-- @seg NAME -->` marker, whatever `NAME` holds
/// (name validity is [`segments`]' concern). Not `@surface` or `@end`.
pub fn is_seg_marker_line(line: &str) -> bool {
    matches!(classify(line), Some(Marker::Seg(_)))
}

/// The `NAME` of a `<!-- @seg NAME -->` line, trimmed, else `None`.
pub fn seg_marker_name(line: &str) -> Option<&str> {
    match classify(line) {
        Some(Marker::Seg(name)) => Some(name.trim()),
        _ => None,
    }
}

/// The trimmed marker lines of `text`, in document order, duplicates kept.
pub fn marker_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| is_marker_line(line))
        .map(|line| line.trim().to_string())
        .collect()
}

/// Extract one surface's bytes from `source.md` (or any source-formatted string). The slice is
/// raw: markers inside it stay. `None` when the named surface marker or its closing
/// `<!-- @end -->` is missing.
///
/// Line-anchored (F-5): marker lines must appear alone on their line, modulo surrounding
/// whitespace. Prose that quotes the marker shape does not match.
pub fn extract_surface<'a>(source: &'a str, surface: &str) -> Option<&'a str> {
    let open = format!("{SURFACE_PREFIX}{surface}{CLOSE_SUFFIX}");

    let mut content_start: Option<usize> = None;
    let mut cursor = 0usize;

    for line in source.split_inclusive('\n') {
        let line_start = cursor;
        cursor += line.len();

        // Trim trailing newline(s) THEN any surrounding whitespace. The whole line is
        // compared to the marker: substring matches in prose are not allowed.
        let trimmed = line.trim_end_matches('\n').trim_end_matches('\r').trim();

        match content_start {
            None => {
                if trimmed == open {
                    content_start = Some(cursor);
                }
            }
            Some(start) => {
                if trimmed == END_MARKER {
                    return Some(&source[start..line_start]);
                }
            }
        }
    }
    None
}

/// `text` without its `@seg` marker lines, each removed with its `\n` or `\r\n`.
/// `Cow::Borrowed` when `text` holds none.
pub fn strip_segment_markers(text: &str) -> Cow<'_, str> {
    if !text.split_inclusive('\n').any(is_seg_marker_line) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.split_inclusive('\n')
            .filter(|line| !is_seg_marker_line(line))
            .collect(),
    )
}

/// One named segment of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment<'a> {
    pub name: &'a str,
    /// 1-indexed line of the `@seg` marker.
    pub line: usize,
    /// The lines after the marker, up to the segment's end. The marker line is not part of it.
    pub text: &'a str,
}

/// Why a text fails the segment coverage check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentError {
    /// This line is not covered by a segment: line 1 is not a `@seg` marker, or an `@end` or
    /// `@surface` marker sits mid-text and closes the open segment.
    Uncovered { line: usize },
    /// The name breaks `^[a-z0-9]+(-[a-z0-9]+)*$`.
    BadName { name: String, line: usize },
    /// The name opens more than one segment.
    Duplicate { name: String, lines: Vec<usize> },
}

impl fmt::Display for SegmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SegmentError::Uncovered { line } => {
                write!(f, "line {line} is not a `<!-- @seg <name> -->` marker")
            }
            SegmentError::BadName { name, line } => write!(
                f,
                "line {line}: segment name {name:?} must be lowercase letters and digits, words joined by `-`"
            ),
            SegmentError::Duplicate { name, lines } => {
                write!(f, "segment name {name:?} is used on lines {lines:?}")
            }
        }
    }
}

impl std::error::Error for SegmentError {}

/// Why a segment lookup by name did not yield one segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentLookup {
    NotFound,
    /// The name opens segments on these 1-indexed lines.
    Ambiguous(Vec<usize>),
}

/// `true` for `^[a-z0-9]+(-[a-z0-9]+)*$`.
pub fn is_segment_name(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Every `@seg` segment of `text`, in order, with no validation.
fn scan(text: &str) -> Vec<Segment<'_>> {
    let mut found: Vec<Segment<'_>> = Vec::new();
    // Index into `found` of the segment still open, and the byte offset where its text began.
    let mut open: Option<(usize, usize)> = None;
    let mut cursor = 0usize;

    for (idx, line) in text.split_inclusive('\n').enumerate() {
        let line_start = cursor;
        cursor += line.len();
        let Some(marker) = classify(line) else {
            continue;
        };
        if let Some((at, start)) = open.take() {
            found[at].text = &text[start..line_start];
        }
        if let Marker::Seg(name) = marker {
            found.push(Segment {
                name,
                line: idx + 1,
                text: "",
            });
            open = Some((found.len() - 1, cursor));
        }
    }
    if let Some((at, start)) = open {
        found[at].text = &text[start..];
    }
    found
}

/// The segments of `text`, after the coverage check: line 1 is a `@seg` marker, no `@end` or
/// `@surface` line sits in the text (it would close a segment and leave the lines after it in
/// none: `Uncovered` at that line), every name is valid and no name repeats. For one slice or
/// one guide; use [`segment_text`] over a whole `source.md`.
pub fn segments(text: &str) -> Result<Vec<Segment<'_>>, SegmentError> {
    let found = scan(text);
    if found.first().map(|s| s.line) != Some(1) {
        return Err(SegmentError::Uncovered { line: 1 });
    }
    let closer = text
        .split_inclusive('\n')
        .position(|line| matches!(classify(line), Some(Marker::Surface | Marker::End)));
    if let Some(idx) = closer {
        return Err(SegmentError::Uncovered { line: idx + 1 });
    }
    if let Some(bad) = found.iter().find(|s| !is_segment_name(s.name)) {
        return Err(SegmentError::BadName {
            name: bad.name.to_string(),
            line: bad.line,
        });
    }
    for (i, seg) in found.iter().enumerate() {
        if found[..i].iter().any(|earlier| earlier.name == seg.name) {
            let lines = found
                .iter()
                .filter(|s| s.name == seg.name)
                .map(|s| s.line)
                .collect();
            return Err(SegmentError::Duplicate {
                name: seg.name.to_string(),
                lines,
            });
        }
    }
    Ok(found)
}

/// The text of the segment `name` over a whole file (both `source.md` surfaces included), with
/// no coverage requirement.
pub fn segment_text<'a>(text: &'a str, name: &str) -> Result<&'a str, SegmentLookup> {
    let mut hits = scan(text).into_iter().filter(|s| s.name == name);
    match (hits.next(), hits.next()) {
        (None, _) => Err(SegmentLookup::NotFound),
        (Some(seg), None) => Ok(seg.text),
        (Some(first), Some(second)) => {
            let mut lines = vec![first.line, second.line];
            lines.extend(hits.map(|s| s.line));
            Err(SegmentLookup::Ambiguous(lines))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    #[test]
    fn is_seg_marker_line_is_a_seg_line_of_any_name_and_nothing_else() {
        for yes in [
            "<!-- @seg a -->",
            "  <!-- @seg a-b -->  ",
            "<!-- @seg a -->\r\n",
            "<!-- @seg Bad_Name -->",
            "<!-- @seg two words -->",
        ] {
            assert!(is_seg_marker_line(yes), "{yes:?}");
        }
        for no in [
            "<!-- @surface s -->",
            "<!-- @end -->",
            "<!-- @seg -->",
            "<!-- @seg a --> trailing",
            "text <!-- @seg a -->",
            "<!-- @seg a <!-- @seg b -->",
            "",
        ] {
            assert!(!is_seg_marker_line(no), "{no:?}");
        }
    }

    #[test]
    fn seg_marker_name_reads_the_name() {
        assert_eq!(seg_marker_name("  <!-- @seg a-b -->\r\n"), Some("a-b"));
        assert_eq!(seg_marker_name("<!-- @end -->"), None);
        assert_eq!(seg_marker_name("<!-- @surface s -->"), None);
        assert_eq!(seg_marker_name("prose"), None);
    }

    #[test]
    fn strip_removes_seg_lines_whole_lf_and_crlf() {
        assert_eq!(strip_segment_markers("<!-- @seg a -->\nx\n"), "x\n");
        assert_eq!(strip_segment_markers("<!-- @seg a -->  \r\nx\r\n"), "x\r\n");
        assert!(matches!(strip_segment_markers("x\n"), Cow::Borrowed("x\n")));
    }

    #[test]
    fn segments_cover_from_line_one() {
        let segs = segments("<!-- @seg a -->\nA\n<!-- @seg b -->\nB\n").unwrap();
        let names: Vec<_> = segs.iter().map(|s| s.name).collect();
        let texts: Vec<_> = segs.iter().map(|s| s.text).collect();
        let lines: Vec<_> = segs.iter().map(|s| s.line).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(texts, ["A\n", "B\n"]);
        assert_eq!(lines, [1, 3]);
        assert_eq!(
            segments("intro\n<!-- @seg a -->\n"),
            Err(SegmentError::Uncovered { line: 1 })
        );
    }

    #[test]
    fn segments_refuse_bad_and_duplicate_names() {
        assert!(matches!(
            segments("<!-- @seg A -->\nx\n"),
            Err(SegmentError::BadName { ref name, line: 1 }) if name == "A"
        ));
        assert!(matches!(
            segments("<!-- @seg a_b -->\nx\n"),
            Err(SegmentError::BadName { ref name, line: 1 }) if name == "a_b"
        ));
        assert_eq!(
            segments("<!-- @seg a -->\nx\n<!-- @seg a -->\ny\n"),
            Err(SegmentError::Duplicate {
                name: "a".to_string(),
                lines: vec![1, 3]
            })
        );
    }

    #[test]
    fn segment_ends_at_end_and_surface_markers() {
        let src = "<!-- @surface s -->\n<!-- @seg a -->\nA\n<!-- @end -->\n\
                   <!-- @surface t -->\n<!-- @seg b -->\nB\n<!-- @end -->\n";
        assert_eq!(segment_text(src, "a"), Ok("A\n"));
        assert_eq!(segment_text(src, "b"), Ok("B\n"));
        assert_eq!(segment_text(src, "c"), Err(SegmentLookup::NotFound));
        // A segment also ends at a following `@surface` line with no `@end`.
        let src = "<!-- @seg a -->\nA\n<!-- @surface t -->\nX\n";
        assert_eq!(segment_text(src, "a"), Ok("A\n"));
    }

    #[test]
    fn segments_refuse_a_mid_text_end_or_surface_marker() {
        assert_eq!(
            segments("<!-- @seg a -->\nA\n<!-- @end -->\nB\n<!-- @seg b -->\nC\n"),
            Err(SegmentError::Uncovered { line: 3 })
        );
        assert_eq!(
            segments("<!-- @seg a -->\nA\n<!-- @surface t -->\nB\n"),
            Err(SegmentError::Uncovered { line: 3 })
        );
        assert_eq!(
            segments("<!-- @surface s -->\n<!-- @seg a -->\nA\n"),
            Err(SegmentError::Uncovered { line: 1 })
        );
    }

    #[test]
    fn segment_text_resolves_over_a_two_surface_file() {
        let src = "<!-- @surface s -->\n<!-- @seg a -->\nA\n<!-- @end -->\n\
                   <!-- @surface t -->\n<!-- @seg b -->\nB\n<!-- @end -->\n";
        assert_eq!(segment_text(src, "a"), Ok("A\n"));
        assert_eq!(segment_text(src, "b"), Ok("B\n"));
    }

    #[test]
    fn segment_text_reports_ambiguous_names() {
        let src = "<!-- @seg a -->\nx\n<!-- @seg a -->\ny\n";
        assert_eq!(
            segment_text(src, "a"),
            Err(SegmentLookup::Ambiguous(vec![1, 3]))
        );
    }

    #[test]
    fn a_marker_quoted_in_prose_is_not_a_marker() {
        assert!(!is_marker_line("see `<!-- @seg a -->` here"));
        assert!(!is_marker_line("// <!-- @seg a -->"));
        assert!(!is_marker_line("<!-- @seg a --> trailing"));
        assert!(is_marker_line("  <!-- @seg a -->  "));
        assert!(is_marker_line("<!-- @surface s -->"));
        assert!(is_marker_line("<!-- @end -->\r"));
    }

    #[test]
    fn a_marker_inside_a_fence_is_a_marker() {
        let text = "```\n<!-- @seg a -->\n```\n";
        assert_eq!(strip_segment_markers(text), "```\n```\n");
    }

    #[test]
    fn marker_lines_keeps_order_and_duplicates() {
        let text = "<!-- @surface s -->\n <!-- @seg a --> \nbody\n<!-- @seg a -->\n<!-- @end -->\n";
        assert_eq!(
            marker_lines(text),
            [
                "<!-- @surface s -->",
                "<!-- @seg a -->",
                "<!-- @seg a -->",
                "<!-- @end -->"
            ]
        );
    }

    #[test]
    fn segment_names_follow_the_kebab_rule() {
        for ok in ["a", "a1", "a-b", "x-1-y"] {
            assert!(is_segment_name(ok), "{ok}");
        }
        for bad in ["", "A", "a_b", "-a", "a-", "a--b", "a b"] {
            assert!(!is_segment_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn extract_handles_inline_string() {
        let src = "<!-- @surface foo -->\nbody\n<!-- @end -->\n";
        assert_eq!(extract_surface(src, "foo"), Some("body\n"));
    }

    #[test]
    fn extract_handles_crlf_line_endings() {
        let src = "<!-- @surface foo -->\r\nbody\r\n<!-- @end -->\r\n";
        assert_eq!(extract_surface(src, "foo"), Some("body\r\n"));
    }

    #[test]
    fn extract_returns_none_when_close_tag_missing() {
        let src = "<!-- @surface foo -->\nbody without close tag\n";
        assert!(extract_surface(src, "foo").is_none());
    }

    #[test]
    fn extract_ignores_marker_quoted_in_prose() {
        // F-5: the previous substring-find() implementation matched the
        // FIRST occurrence of `<!-- @surface foo -->` anywhere in the file,
        // including prose that quoted the marker shape. Line-anchored
        // matching must skip the quoted reference and find the real marker.
        let src = "Editor note: never embed `<!-- @surface foo -->` literal text in prose.\n\
                   <!-- @surface foo -->\n\
                   real body\n\
                   <!-- @end -->\n";
        assert_eq!(extract_surface(src, "foo"), Some("real body\n"));
    }

    #[test]
    fn extract_ignores_close_marker_quoted_in_prose() {
        // Symmetric F-5 case: an inline `<!-- @end -->` reference in body
        // prose must not terminate the surface early.
        let src = "<!-- @surface foo -->\n\
                   body line 1\n\
                   see the `<!-- @end -->` marker below for the actual end.\n\
                   body line 2\n\
                   <!-- @end -->\n";
        let result = extract_surface(src, "foo").unwrap();
        assert!(
            result.contains("body line 2"),
            "extractor terminated early at quoted close marker; got:\n{result}"
        );
        assert!(
            result.contains("see the `<!-- @end -->` marker below"),
            "quoted close marker line should be part of body, got:\n{result}"
        );
    }

    #[test]
    fn extract_tolerates_trailing_whitespace_on_marker() {
        // Defensive: a stray trailing space after the marker (common from
        // editor auto-trim mishaps) should not break extraction.
        let src = "<!-- @surface foo -->   \nbody\n<!-- @end -->  \n";
        assert_eq!(extract_surface(src, "foo"), Some("body\n"));
    }

    #[test]
    fn extract_requires_marker_on_its_own_line() {
        // F-5: a marker that's NOT alone on a line (e.g. prefixed by other
        // text on the same line) should not match. Prevents accidents like
        // `// <!-- @surface foo -->` in code comments from being parsed.
        let src = "// <!-- @surface foo -->\nnot a real surface\n// <!-- @end -->\n";
        assert!(
            extract_surface(src, "foo").is_none(),
            "marker prefixed by `// ` must not be matched as a real surface"
        );
    }
}
