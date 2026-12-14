//! Assembly of segmented prompt files: a segment whose body is the single line
//! `<!-- @box -->` takes its text from a file in the box folder,
//! `<files_dir>/<entry-key>/<segment>.md`.
//!
//! `std` only: `build.rs` includes this file with `#[path]`, like `prompt_markers.rs`, and
//! reaches the parser as `super::prompt_markers` (both are root modules there).

use super::prompt_markers::{is_marker_line, is_seg_marker_line, seg_marker_name};
use std::fmt;
use std::path::{Path, PathBuf};

/// The marker line that stands for a segment's whole body.
pub const BOX_MARKER: &str = "<!-- @box -->";

/// The folder of the box text files, relative to the manifest folder.
pub const BOX_TEXT_DIR: &str = "docs/boxes/context-engineering/composition/files";

/// The segmented prompt files, relative to the manifest folder.
pub const PROMPT_SOURCES: &[&str] = &[
    "src/prompts/source.md",
    "src/prompts/workspace_onboarding_prompt.md",
    "src/prompts/guides/iron-laws-detail.md",
    "src/prompts/guides/librarian.md",
    "src/prompts/guides/librarian-runtime.md",
    "src/prompts/guides/progressive-disclosure.md",
    "src/prompts/guides/project-activation-bootstrap.md",
    "src/prompts/guides/project-activation-bootstrap-reminder.md",
    "src/prompts/guides/project-activation-bootstrap-subagent.md",
    "src/prompts/guides/scribe.md",
    "src/prompts/guides/context-miner.md",
    "src/prompts/guides/scripting.md",
    "src/prompts/guides/symbol-navigation.md",
    "src/prompts/guides/tracker-conventions.md",
    "src/prompts/guides/workspace-state.md",
    "src/prompts/guides/write-answers.md",
];

/// Why an assembly stopped; the build prints it and fails.
#[derive(Debug, PartialEq, Eq)]
pub enum AssemblyError {
    /// A `@box` line that is not the whole body of a segment (1-based line).
    BoxNotAlone { line: usize },
    /// A `@box` segment with no text file.
    NoText { segment: String },
    /// A `@box` segment with more than one text file.
    ManyTexts {
        segment: String,
        found: Vec<PathBuf>,
    },
    /// A text file with no final newline, while a line follows its `@box` line.
    NoTrailingNewline { segment: String },
    /// A folder or file that could not be read.
    Read { path: PathBuf, error: String },
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BoxNotAlone { line } => write!(
                f,
                "line {line}: `{BOX_MARKER}` must be the whole body of a segment (a `@seg` line before it, a marker line or the end after it)"
            ),
            Self::NoText { segment } => write!(
                f,
                "segment `{segment}` is `{BOX_MARKER}` but has no text file `{BOX_TEXT_DIR}/<entry-key>/{segment}.md`"
            ),
            Self::ManyTexts { segment, found } => {
                let paths: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
                write!(
                    f,
                    "segment `{segment}` has {} text files, expected one: {}",
                    found.len(),
                    paths.join(", ")
                )
            }
            Self::NoTrailingNewline { segment } => write!(
                f,
                "the text file of segment `{segment}` ({BOX_TEXT_DIR}/<entry-key>/{segment}.md) must end with a newline: a line follows its `{BOX_MARKER}` line"
            ),
            Self::Read { path, error } => write!(f, "cannot read {}: {error}", path.display()),
        }
    }
}

impl std::error::Error for AssemblyError {}

/// `true` when the trimmed line is the `@box` marker.
pub fn is_box_line(line: &str) -> bool {
    line.trim() == BOX_MARKER
}

/// The one file `files_dir/*/<segment>.md`. A missing `files_dir` is zero matches.
pub fn find_box_text(files_dir: &Path, segment: &str) -> Result<PathBuf, AssemblyError> {
    let read = |path: &Path, e: std::io::Error| AssemblyError::Read {
        path: path.to_path_buf(),
        error: e.to_string(),
    };
    let mut found = Vec::new();
    match std::fs::read_dir(files_dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|e| read(files_dir, e))?;
                let candidate = entry.path().join(format!("{segment}.md"));
                if entry.path().is_dir() && candidate.is_file() {
                    found.push(candidate);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(read(files_dir, e)),
    }
    found.sort();
    match found.len() {
        0 => Err(AssemblyError::NoText {
            segment: segment.to_string(),
        }),
        1 => Ok(found.remove(0)),
        _ => Err(AssemblyError::ManyTexts {
            segment: segment.to_string(),
            found,
        }),
    }
}

/// `text` with each `@box` line replaced by the bytes of its text file; every marker line is
/// kept. A `@box` line is legal only after a `@seg` line and before a marker line or the end.
pub fn assemble(text: &str, files_dir: &Path) -> Result<String, AssemblyError> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        if !is_box_line(line) {
            out.push_str(line);
            continue;
        }
        let name = i
            .checked_sub(1)
            .and_then(|p| seg_marker_name(lines[p]))
            .filter(|_| lines.get(i + 1).is_none_or(|next| is_marker_line(next)))
            .ok_or(AssemblyError::BoxNotAlone { line: i + 1 })?;
        let path = find_box_text(files_dir, name)?;
        let bytes = std::fs::read_to_string(&path).map_err(|e| AssemblyError::Read {
            path: path.clone(),
            error: e.to_string(),
        })?;
        if !bytes.ends_with('\n') && i + 1 < lines.len() {
            return Err(AssemblyError::NoTrailingNewline {
                segment: name.to_string(),
            });
        }
        out.push_str(&bytes);
    }
    Ok(out)
}

/// `(segment name, marker line)` of each `@box` segment, 1-based, for the checks.
pub fn box_segments(text: &str) -> Vec<(String, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    (1..lines.len())
        .filter(|&i| is_box_line(lines[i]) && is_seg_marker_line(lines[i - 1]))
        .filter_map(|i| seg_marker_name(lines[i - 1]).map(|n| (n.to_string(), i)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::prompt_markers::extract_surface;

    fn put(dir: &Path, key: &str, seg: &str, body: &str) {
        let d = dir.join(key);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("{seg}.md")), body).unwrap();
    }

    #[test]
    fn a_text_without_box_lines_is_returned_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let src = "<!-- @seg a -->\nA\n";
        assert_eq!(assemble(src, dir.path()).unwrap(), src);
    }

    #[test]
    fn a_box_segment_takes_its_text_file() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k1", "a", "A1\n\nA2\n");
        let src = "<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nB\n";
        assert_eq!(
            assemble(src, dir.path()).unwrap(),
            "<!-- @seg a -->\nA1\n\nA2\n<!-- @seg b -->\nB\n"
        );
    }

    #[test]
    fn a_crlf_box_line_is_a_box_line() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k1", "a", "A1\r\nA2\r\n");
        let src = "<!-- @seg a -->\r\n<!-- @box -->\r\n<!-- @seg b -->\r\nB\r\n";
        assert_eq!(
            assemble(src, dir.path()).unwrap(),
            "<!-- @seg a -->\r\nA1\r\nA2\r\n<!-- @seg b -->\r\nB\r\n"
        );
    }

    #[test]
    fn a_text_without_a_trailing_newline_is_inserted_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k", "z", "last");
        assert_eq!(
            assemble("<!-- @seg z -->\n<!-- @box -->\n", dir.path()).unwrap(),
            "<!-- @seg z -->\nlast"
        );
    }

    #[test]
    fn a_text_without_a_trailing_newline_before_another_line_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k", "a", "A");
        let err = assemble(
            "<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nB\n",
            dir.path(),
        )
        .unwrap_err();
        assert_eq!(
            err,
            AssemblyError::NoTrailingNewline {
                segment: "a".into()
            }
        );
        assert!(err.to_string().contains("`a`"));
        // A line that is `@end` follows too.
        assert_eq!(
            assemble(
                "<!-- @surface s -->\n<!-- @seg a -->\n<!-- @box -->\n<!-- @end -->\n",
                dir.path()
            ),
            Err(AssemblyError::NoTrailingNewline {
                segment: "a".into()
            })
        );
    }

    #[test]
    fn a_box_segment_before_end_keeps_the_surface_slice() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k", "a", "A\n");
        let src = "<!-- @surface s -->\n<!-- @seg a -->\n<!-- @box -->\n<!-- @end -->\n";
        let assembled = assemble(src, dir.path()).unwrap();
        assert_eq!(
            extract_surface(&assembled, "s"),
            Some("<!-- @seg a -->\nA\n")
        );
    }

    #[test]
    fn a_box_line_with_other_body_text_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k", "a", "A\n");
        assert_eq!(
            assemble("<!-- @seg a -->\n<!-- @box -->\nmore\n", dir.path()),
            Err(AssemblyError::BoxNotAlone { line: 2 })
        );
        assert_eq!(
            assemble("prose\n<!-- @box -->\n", dir.path()),
            Err(AssemblyError::BoxNotAlone { line: 2 })
        );
        assert_eq!(
            assemble("<!-- @box -->\n", dir.path()),
            Err(AssemblyError::BoxNotAlone { line: 1 })
        );
    }

    #[test]
    fn a_missing_text_is_refused_naming_the_segment() {
        let dir = tempfile::tempdir().unwrap();
        let err = assemble("<!-- @seg a -->\n<!-- @box -->\n", dir.path()).unwrap_err();
        assert_eq!(
            err,
            AssemblyError::NoText {
                segment: "a".into()
            }
        );
        assert!(err.to_string().contains("`a`"));
        // A files_dir that does not exist is zero matches too.
        let missing = dir.path().join("nope");
        assert!(matches!(
            find_box_text(&missing, "a"),
            Err(AssemblyError::NoText { .. })
        ));
    }

    #[test]
    fn two_texts_for_one_segment_are_refused_naming_both() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "k1", "a", "1\n");
        put(dir.path(), "k2", "a", "2\n");
        let err = assemble("<!-- @seg a -->\n<!-- @box -->\n", dir.path()).unwrap_err();
        match &err {
            AssemblyError::ManyTexts { segment, found } => {
                assert_eq!(segment, "a");
                assert_eq!(found.len(), 2);
                assert!(found.contains(&dir.path().join("k1").join("a.md")));
                assert!(found.contains(&dir.path().join("k2").join("a.md")));
            }
            other => panic!("{other:?}"),
        }
        let shown = err.to_string();
        assert!(shown.contains("k1") && shown.contains("k2"), "{shown}");
    }

    #[test]
    fn box_segments_lists_only_box_segments() {
        assert_eq!(
            box_segments("<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nB\n"),
            vec![("a".to_string(), 1)]
        );
    }
}
