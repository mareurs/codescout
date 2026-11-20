//! Plain names and verb discovery for `codescout box`.
//!
//! A box key and a verb name are plain names: they are checked before a path is built from them.
//! A verb is a file `.codescout/scripts/<box-key>/<verb>.py` (the root box: directly in
//! `.codescout/scripts/`). Its name is the file stem and its description is the first line of its
//! module docstring, read as text: the binary never starts Python to list verbs.

use std::path::{Path, PathBuf};

/// Where verbs live, repo-relative.
pub const SCRIPTS_DIR: &str = ".codescout/scripts";
/// Where a box keeps its state, repo-relative.
pub const STATE_DIR: &str = ".codescout/state";

/// One verb of a box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verb {
    /// The file stem.
    pub name: String,
    /// The first line of the module docstring; empty when the file has none.
    pub description: String,
    /// The script file.
    pub path: PathBuf,
}

/// `s` when it is a plain name: not empty, no `/`, no `\`, no `..`, no leading `.`. The error is
/// the reason, ready for a `NOT SHOWN` or `NOT DONE` line.
pub fn plain_name(s: &str) -> Result<&str, String> {
    let bad = if s.is_empty() {
        "it is empty"
    } else if s.contains('/') || s.contains('\\') {
        "it holds a path separator"
    } else if s.contains("..") {
        "it holds `..`"
    } else if s.starts_with('.') {
        "it starts with `.`"
    } else if s.contains(':') {
        "it holds `:`"
    } else if s.contains('\0') {
        "it holds a NUL byte"
    } else {
        return Ok(s);
    };
    Err(format!(
        "{s:?} is not a plain name ({bad}); give a box key or verb name such as `frictions` or `file`"
    ))
}

/// The folder that holds the verbs of `box_key`; `None` is the root box.
fn scripts_dir(root: &Path, box_key: Option<&str>) -> PathBuf {
    match box_key {
        Some(key) => root.join(SCRIPTS_DIR).join(key),
        None => root.join(SCRIPTS_DIR),
    }
}

/// The verbs of `box_key` (`None`: the root box), sorted by name. A key that is not a plain name
/// has none. Only regular `*.py` files directly in the folder count, and a file whose stem is not
/// a plain name is left out.
pub fn verbs(root: &Path, box_key: Option<&str>) -> Vec<Verb> {
    if box_key.is_some_and(|k| plain_name(k).is_err()) {
        return Vec::new();
    }
    let Ok(read) = std::fs::read_dir(scripts_dir(root, box_key)) else {
        return Vec::new();
    };
    let mut out: Vec<Verb> = read
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("py") {
                return None;
            }
            if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_string();
            plain_name(&name).ok()?;
            let description = std::fs::read(&path)
                .map(|b| docstring_line(&String::from_utf8_lossy(&b)))
                .unwrap_or_default();
            Some(Verb {
                name,
                description,
                path,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The names of the folders directly under `<root>/<base>` (repo-relative `base`), sorted. Only
/// plain names and real directories (a linked folder is followed by `metadata`, as a path would).
/// The callers pass `.codescout/scripts`, `.codescout/state` and the lifecycle folders of
/// `docs/trackers`. A `__pycache__` folder (the bytecode cache Python writes beside an imported
/// module) is no box and is left out.
pub fn folders(root: &Path, base: &str) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(root.join(base)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = read
        .flatten()
        .filter(|e| std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n != "__pycache__" && plain_name(n).is_ok())
        .collect();
    out.sort();
    out
}

/// The first line of the module docstring of `text`: the first non-empty line after an opening
/// `"""` or `'''` that is the first statement of the file (comment lines and blank lines come
/// before it, as Python reads them), trimmed, with the closing quotes removed. A one-quote
/// docstring (`"text"` or `'text'`) that closes on its own line gives
/// its text. Empty when the file has no docstring first. This reads text and starts no Python.
pub fn docstring_line(text: &str) -> String {
    let mut lines = text.lines();
    // The first statement line: Python reads a comment (a shebang, an encoding declaration, a
    // copyright header) and a blank line as no statement.
    let first = loop {
        let Some(line) = lines.next() else {
            return String::new();
        };
        let t = line.trim().trim_start_matches('\u{feff}');
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        break t;
    };
    // An optional string prefix that keeps a docstring a docstring.
    let body = first.trim_start_matches(['r', 'R', 'u', 'U']);
    let quote = if body.starts_with("\"\"\"") {
        "\"\"\""
    } else if body.starts_with("'''") {
        "'''"
    } else {
        return one_quote_docstring(first);
    };
    let mut rest = &body[3..];
    loop {
        if let Some(end) = rest.find(quote) {
            return rest[..end].trim().to_string();
        }
        let t = rest.trim();
        if !t.is_empty() {
            return t.to_string();
        }
        match lines.next() {
            Some(line) => rest = line,
            None => return String::new(),
        }
    }
}

/// The text of `first` when it is one complete `"..."` or `'...'` literal (nothing but a comment
/// after it), trimmed; empty otherwise. A prefixed literal gives no line.
fn one_quote_docstring(first: &str) -> String {
    let Some(quote) = first.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        return String::new();
    };
    let mut escaped = false;
    for (i, c) in first.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            let after = first[i + 1..].trim();
            return if after.is_empty() || after.starts_with('#') {
                first[1..i].trim().to_string()
            } else {
                String::new()
            };
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_name_refuses_paths() {
        for bad in ["", "..", "a/b", "a\\b", ".x", "/abs", "a:b", "C:x"] {
            assert!(plain_name(bad).is_err(), "{bad:?} must be refused");
        }
        for good in ["albert-feedback", "file"] {
            assert_eq!(plain_name(good), Ok(good));
        }
    }

    #[test]
    fn the_docstring_line_is_the_first_nonempty_line() {
        assert_eq!(
            docstring_line("\"\"\"File one finding.\n\nMore.\"\"\"\nimport os\n"),
            "File one finding."
        );
        assert_eq!(
            docstring_line(
                "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n\n'''\n  Opens it.\n'''\n"
            ),
            "Opens it."
        );
        assert_eq!(docstring_line("\"\"\"One line.\"\"\"\n"), "One line.");
        assert_eq!(docstring_line("r\"\"\"Raw.\n\"\"\"\n"), "Raw.");
    }
    #[test]
    fn docstring_line_reads_a_one_quote_docstring() {
        assert_eq!(docstring_line("\"One line.\"\n"), "One line.");
        assert_eq!(docstring_line("'One line.'\n"), "One line.");
        assert_eq!(docstring_line("\"  Padded.  \"\nimport os\n"), "Padded.");
        // A prefixed or f-string, and a literal that does not close on its line, give no line.
        assert_eq!(docstring_line("f\"x\"\n"), "");
        assert_eq!(docstring_line("\"open\n"), "");
        assert_eq!(docstring_line("r\"x\"\n"), "");
        assert_eq!(docstring_line("u\"x\"\n"), "");
        assert_eq!(docstring_line("R'x'\n"), "");
    }

    #[test]
    fn no_first_statement_docstring_means_an_empty_description() {
        assert_eq!(docstring_line(""), "");
        assert_eq!(docstring_line("import os\n\"\"\"late\"\"\"\n"), "");
        assert_eq!(docstring_line("# comment\n\"\"\"late\"\"\"\n"), "late");
        assert_eq!(
            docstring_line("# Copyright\n\n# License\n'''Doc.\n'''\n"),
            "Doc."
        );
        assert_eq!(docstring_line("\"\"\"\n\"\"\"\n"), "");
        assert_eq!(docstring_line("x = '''a'''\n"), "");
    }

    #[test]
    fn verbs_are_py_files_sorted_by_stem() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(".codescout/scripts/l");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.py"), "\"\"\"B.\"\"\"\n").unwrap();
        std::fs::write(dir.join("a.py"), "").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::create_dir(dir.join("sub.py")).unwrap();
        let v = verbs(d.path(), Some("l"));
        let names: Vec<_> = v.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(v[1].description, "B.");
        // A folder that a traversal would reach: without the guard it would list `x`.
        let sibling = d.path().join(".codescout/l");
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(sibling.join("x.py"), "").unwrap();
        assert!(verbs(d.path(), Some("../l")).is_empty());
        assert!(verbs(d.path(), None).is_empty());
    }
}
