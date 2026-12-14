//! What a write answer says about the write: the lines it changed, in the file
//! after the write, and the checks that ran and passed (CAP-18).

use git2::{DiffOptions, Patch};
use serde_json::{json, Value};

/// The most ranges one answer lists. More ranges end in one `"+N more"` entry.
// cap-class: RESULT_CAP write_report.lines — probed
const MAX_RANGES: usize = 10;

/// A check that ran on a write and passed. A check that was skipped, or that
/// ended in a warning, is never listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Syntax,
    Symbols,
}

impl Check {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Check::Syntax => "syntax",
            Check::Symbols => "symbols",
        }
    }
}

/// The 1-based, inclusive line ranges of `after` that differ from `before`.
/// A pure deletion names the line before the seam. An empty `after`, no change
/// and a diff error all give an empty list: the answer then claims nothing.
pub(crate) fn changed_lines(before: &str, after: &str) -> Vec<String> {
    if after.is_empty() {
        return Vec::new();
    }
    let mut opts = DiffOptions::new();
    opts.context_lines(0);
    let Ok(patch) = Patch::from_buffers(
        before.as_bytes(),
        None,
        after.as_bytes(),
        None,
        Some(&mut opts),
    ) else {
        return Vec::new();
    };
    let mut ranges: Vec<String> = Vec::new();
    for i in 0..patch.num_hunks() {
        let Ok((hunk, _)) = patch.hunk(i) else {
            continue;
        };
        let start = hunk.new_start();
        let len = hunk.new_lines();
        if len > 0 {
            ranges.push(format!("{start}-{}", start + len - 1));
        } else {
            let seam = start.max(1);
            ranges.push(format!("{seam}-{seam}"));
        }
    }
    if ranges.len() > MAX_RANGES {
        let more = ranges.len() - MAX_RANGES;
        ranges.truncate(MAX_RANGES);
        ranges.push(format!("+{more} more"));
    }
    ranges
}

/// `[Syntax]` when the file's language has a tree-sitter grammar and the file parses after the
/// write; otherwise nothing. `detect_language` also names languages without a grammar (C, Ruby,
/// markdown), where `has_syntax_errors` answers `false` without parsing, and a file that did not
/// parse before the write passes every "parsed before, does not parse after" guard: in both cases
/// the check says nothing about this write, so it is not listed.
pub(crate) fn syntax_checked(path: &std::path::Path, after: &str) -> Vec<Check> {
    let parsed = crate::ast::detect_language(path).is_some_and(|lang| {
        crate::ast::get_ts_language(lang).is_some() && !crate::ast::has_syntax_errors(after, lang)
    });
    if parsed {
        vec![Check::Syntax]
    } else {
        Vec::new()
    }
}

/// `["1-N"]` for content of N > 0 lines, `[]` for empty content.
pub(crate) fn whole_file_lines(content: &str) -> Vec<String> {
    match content.lines().count() {
        0 => Vec::new(),
        n => vec![format!("1-{n}")],
    }
}

/// Write `lines` and `checked` onto a write answer. A bare string answer
/// becomes `{"status": <it>}`. A held write (`pending_ack`) and any other
/// shape come back unchanged.
pub(crate) fn annotate(answer: Value, lines: Vec<String>, checked: &[Check]) -> Value {
    let mut obj = match answer {
        Value::String(status) => {
            let mut m = serde_json::Map::new();
            m.insert("status".into(), Value::String(status));
            m
        }
        Value::Object(m) if !m.contains_key("pending_ack") => m,
        other => return other,
    };
    obj.insert("lines".into(), json!(lines));
    obj.insert(
        "checked".into(),
        json!(checked.iter().map(|c| c.as_str()).collect::<Vec<_>>()),
    );
    Value::Object(obj)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_changed_line_is_its_own_range() {
        assert_eq!(changed_lines("a\nb\nc\n", "a\nB\nc\n"), vec!["2-2"]);
    }

    #[test]
    fn a_grown_block_names_its_new_extent() {
        assert_eq!(changed_lines("a\nb\nc\n", "a\nx\ny\nz\nc\n"), vec!["2-4"]);
    }

    #[test]
    fn a_pure_deletion_names_the_line_before_the_seam() {
        assert_eq!(
            changed_lines("a\nb\nc\nd\ne\n", "a\nb\nd\ne\n"),
            vec!["2-2"]
        );
        assert_eq!(changed_lines("a\nb\n", "b\n"), vec!["1-1"]);
    }

    #[test]
    fn separate_hunks_are_separate_ranges() {
        assert_eq!(
            changed_lines("1\n2\n3\n4\n5\n", "X\n2\n3\n4\nY\n"),
            vec!["1-1", "5-5"]
        );
    }

    #[test]
    fn more_than_ten_ranges_are_capped() {
        let before: String = (0..30).map(|i| format!("{i}\n")).collect();
        let after: String = (0..30)
            .map(|i| {
                if i % 2 == 0 {
                    format!("x{i}\n")
                } else {
                    format!("{i}\n")
                }
            })
            .collect();
        let got = changed_lines(&before, &after);
        assert_eq!(got.len(), 11);
        assert_eq!(got[0], "1-1");
        assert_eq!(got[10], "+5 more");
    }

    #[test]
    fn no_change_is_no_range() {
        assert!(changed_lines("a\nb\n", "a\nb\n").is_empty());
    }

    #[test]
    fn an_emptied_file_has_no_range() {
        assert!(changed_lines("a\nb\n", "").is_empty());
    }

    #[test]
    fn crlf_and_a_missing_final_newline_count_like_read_file() {
        assert_eq!(
            changed_lines("a\r\nb\r\nc\r\n", "a\r\nB\r\nc\r\n"),
            vec!["2-2"]
        );
        assert_eq!(changed_lines("a\nb", "a\nB"), vec!["2-2"]);
    }

    #[test]
    fn whole_file_counts_lines() {
        assert_eq!(whole_file_lines("a\nb\nc\n"), vec!["1-3"]);
        assert_eq!(whole_file_lines("a\nb"), vec!["1-2"]);
        assert!(whole_file_lines("").is_empty());
    }

    #[test]
    fn annotate_promotes_ok_and_keeps_fields() {
        let a = annotate(json!("ok"), vec!["2-4".into()], &[Check::Syntax]);
        assert_eq!(
            a,
            json!({"status": "ok", "lines": ["2-4"], "checked": ["syntax"]})
        );
        let b = annotate(json!({"status": "ok", "warning": "W"}), vec![], &[]);
        assert_eq!(
            b,
            json!({"status": "ok", "warning": "W", "lines": [], "checked": []})
        );
    }

    #[test]
    fn annotate_leaves_a_held_write_alone() {
        let held = json!({"pending_ack": "@ack_x"});
        assert_eq!(
            annotate(held.clone(), vec!["1-1".into()], &[Check::Syntax]),
            held
        );
    }

    #[test]
    fn syntax_is_listed_only_for_a_grammar_and_a_file_that_parses() {
        use std::path::Path;
        assert_eq!(
            syntax_checked(Path::new("a.rs"), "fn a() {}\n"),
            vec![Check::Syntax]
        );
        // No tree-sitter grammar: `has_syntax_errors` answers false without parsing.
        assert!(syntax_checked(Path::new("a.md"), "# x\n").is_empty());
        assert!(syntax_checked(Path::new("a.c"), "int f( {\n").is_empty());
        assert!(syntax_checked(Path::new("notes.txt"), "x\n").is_empty());
        // A file that does not parse after the write says nothing about the edit.
        assert!(syntax_checked(Path::new("a.rs"), "fn a( {\n").is_empty());
    }
}
