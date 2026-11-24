//! Plain names and verb discovery for `codescout box`.
//!
//! A box key and a verb name are plain names: they are checked before a path is built from them.
//! A verb is a file `.codescout/box/scripts/<box-key>/<verb>.py` (the root box and its ledger
//! `runtime`: directly in `.codescout/box/scripts/`). Its name is the file stem and its description is
//! the first line of its module docstring, read as text: the binary never starts Python to list
//! verbs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::core;
use super::new::ROOT_LEDGER;
use crate::librarian::lifecycle::collection::is_live_collection;
use crate::librarian::lifecycle::layout::{Lifecycle, TRACKERS_DIR};

/// The one folder the box system keeps in a repository, repo-relative: templates, verbs and the
/// state of the verbs. `SCRIPTS_DIR`, `STATE_DIR`, `TEMPLATES_DIR` and `BATCH_DIR` are this folder
/// plus a name (a `const` cannot join `&str` constants, so each spells its literal; a unit test
/// pins that each is so derived).
pub const BOX_DIR: &str = ".codescout/box";
/// Where verbs live, repo-relative.
pub const SCRIPTS_DIR: &str = ".codescout/box/scripts";
/// Where a box keeps its state, repo-relative.
pub const STATE_DIR: &str = ".codescout/box/state";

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

/// The folder that holds the verbs of `box_key`, repo-relative; `None` is the root box. The root
/// ledger's verbs are the root verbs, so its key names the root folder too.
fn scripts_rel(box_key: Option<&str>) -> String {
    match box_key {
        Some(key) if key != ROOT_LEDGER => format!("{SCRIPTS_DIR}/{key}"),
        _ => SCRIPTS_DIR.to_string(),
    }
}

/// [`scripts_rel`] under `root`.
pub(super) fn scripts_dir(root: &Path, box_key: Option<&str>) -> PathBuf {
    root.join(scripts_rel(box_key))
}

/// Every `.py` file of `box_key` (`None`: the root box), sorted by name, the files that never run
/// included (`list.py`): [`shadowed`] reports those, [`verbs`] and [`script`] leave them out. A key
/// that is not a plain name has none. Only regular `*.py` files directly in the folder count, and a
/// file whose stem is not a plain name is left out.
fn scripts(root: &Path, box_key: Option<&str>) -> Vec<Verb> {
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

/// The own verbs of `box_key` (`None`: the root box), sorted by name: its scripts without the ones
/// named like a core verb, which the binary answers, and, for the root ledger, without the ones a
/// live box has as its key ([`a_box_has_the_name`]).
pub fn verbs(root: &Path, box_key: Option<&str>) -> Vec<Verb> {
    scripts(root, box_key)
        .into_iter()
        .filter(|v| !core::is_core(&v.name) && !a_box_has_the_name(root, box_key, &v.name))
        .collect()
}

/// Whether the script `name` of `box_key` never runs because a live box has `name` as its key: true
/// only for the root ledger, whose scripts are the root scripts. `codescout box <name>` opens that
/// box, so `codescout box runtime <name>` does not run the script either.
fn a_box_has_the_name(root: &Path, box_key: Option<&str>, name: &str) -> bool {
    box_key == Some(ROOT_LEDGER) && is_live_collection(root, name)
}

/// The scripts of the box `key` that never run because a core verb has their name, as
/// repo-relative paths, sorted. `check.py` is not one of them: it runs after the core findings.
pub fn shadowed(root: &Path, key: &str) -> Vec<String> {
    scripts(root, Some(key))
        .into_iter()
        .filter(|v| core::never_runs_a_script(&v.name))
        .map(|v| format!("{}/{}.py", scripts_rel(Some(key)), v.name))
        .collect()
}

/// The script `name` of `box_key` (`None`: the root box) that can run: `None` for a name that
/// never runs a script ([`core::never_runs_a_script`]: every core verb but `check`: `add`, `close`,
/// `decisions`, `edit`, `find`, `help`, `list`, `now`, `reaffirm`, `show`, `supersede`,
/// `timeline`), even when the file exists. `check` finds `check.py` through it, because `check.py`
/// runs after the core `check`. [`shadowed`] reads the files that never run. A root script that a
/// live box has as its key is no script of the root ledger ([`a_box_has_the_name`]).
pub fn script(root: &Path, box_key: Option<&str>, name: &str) -> Option<Verb> {
    if core::never_runs_a_script(name) || a_box_has_the_name(root, box_key, name) {
        return None;
    }
    scripts(root, box_key).into_iter().find(|v| v.name == name)
}

/// The names of the folders directly under `<root>/<base>` (repo-relative `base`), sorted. Only
/// plain names and real directories (a linked folder is followed by `metadata`, as a path would).
/// The callers pass `.codescout/box/scripts`, `.codescout/box/state` and the lifecycle folders of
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

/// The keys of the folders of every live collection (ledgers, streams and temp collections), sorted.
/// A folder with no readme is among them: loading it says it is no collection.
pub fn live_keys(root: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for lc in [Lifecycle::Ledger, Lifecycle::Stream, Lifecycle::Temp] {
        for name in folders(root, &format!("{TRACKERS_DIR}/{}", lc.dir_name())) {
            keys.insert(name);
        }
    }
    keys
}

/// The first line of the module docstring of `text`: the first non-empty line after an opening
/// `"""` or `'''` that is the first statement of the file (comment lines and blank lines come
/// before it, as Python reads them), trimmed, with the closing quotes removed. A one-quote
/// docstring (`"text"` or `'text'`) that closes on its own line gives
/// its text. Empty when the file has no docstring first. This reads text and starts no Python.
pub fn docstring_line(text: &str) -> String {
    let mut lines = text.lines();
    let Some(first) = first_statement(&mut lines) else {
        return String::new();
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

/// The first statement line of a Python file, trimmed: Python reads a comment (a shebang, an
/// encoding declaration, a copyright header) and a blank line as no statement. `lines` stays
/// positioned after it. `None` when the file has no statement line.
fn first_statement<'a>(lines: &mut std::str::Lines<'a>) -> Option<&'a str> {
    lines.find_map(|line| {
        let t = line.trim().trim_start_matches('\u{feff}');
        (!t.is_empty() && !t.starts_with('#')).then_some(t)
    })
}

/// The whole module docstring of `text`, dedented as `inspect.cleandoc` does (the first line
/// trimmed, the common indent of the other lines removed, blank lines at both ends dropped), with
/// the same notion of "first statement" as [`docstring_line`]. Empty when the file has no
/// docstring first, and when a triple-quoted one never closes: the rest of the file is then code,
/// not a description. This reads text and starts no Python; escape sequences stay as written.
pub fn docstring(text: &str) -> String {
    let mut lines = text.lines();
    let Some(first) = first_statement(&mut lines) else {
        return String::new();
    };
    let body = first.trim_start_matches(['r', 'R', 'u', 'U']);
    let quote = if body.starts_with("\"\"\"") {
        "\"\"\""
    } else if body.starts_with("'''") {
        "'''"
    } else {
        return one_quote_docstring(first);
    };
    // Raw lines of the docstring: the rest of the opening line, then whole lines up to the one
    // that holds the closing quotes (its text before them is the last line).
    let mut raw: Vec<&str> = Vec::new();
    let mut current = &body[3..];
    loop {
        if let Some(end) = current.find(quote) {
            raw.push(&current[..end]);
            break;
        }
        raw.push(current);
        match lines.next() {
            Some(line) => current = line,
            None => return String::new(),
        }
    }
    dedent(&raw)
}

/// `raw` as one text: the first line trimmed, the common indent of the others removed, trailing
/// whitespace of every line cut, blank lines at both ends dropped.
fn dedent(raw: &[&str]) -> String {
    let indent = |l: &str| l.chars().take_while(|c| c.is_whitespace()).count();
    let common = raw
        .iter()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent(l))
        .min()
        .unwrap_or(0);
    let mut out: Vec<String> = raw
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let kept = if i == 0 {
                l.trim_start().to_string()
            } else {
                l.chars().skip(common.min(indent(l))).collect()
            };
            kept.trim_end().to_string()
        })
        .collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let start = out.iter().position(|l| !l.is_empty()).unwrap_or(out.len());
    out[start..].join("\n")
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

    /// Every folder the box system keeps in a repository sits under `BOX_DIR`.
    #[test]
    fn the_box_folders_derive_from_one_constant() {
        use super::super::batch::BATCH_DIR;
        use super::super::open::ROOT_VERB_TESTS_DIR;
        use super::super::templates::TEMPLATES_DIR;
        assert_eq!(BOX_DIR, ".codescout/box");
        assert_eq!(SCRIPTS_DIR, format!("{BOX_DIR}/scripts"));
        assert_eq!(STATE_DIR, format!("{BOX_DIR}/state"));
        assert_eq!(TEMPLATES_DIR, format!("{BOX_DIR}/templates"));
        assert_eq!(BATCH_DIR, format!("{STATE_DIR}/batched"));
        assert_eq!(ROOT_VERB_TESTS_DIR, format!("{SCRIPTS_DIR}/tests"));
    }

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
    fn the_scripts_of_the_root_ledger_are_the_root_scripts() {
        let root = Path::new("/r");
        assert_eq!(scripts_dir(root, Some(ROOT_LEDGER)), root.join(SCRIPTS_DIR));
        assert_eq!(scripts_dir(root, None), root.join(SCRIPTS_DIR));
        assert_eq!(
            scripts_dir(root, Some("frictions")),
            root.join(SCRIPTS_DIR).join("frictions")
        );
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join(SCRIPTS_DIR);
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("list.py"), "print(1)\n").unwrap();
        assert_eq!(
            shadowed(dir.path(), ROOT_LEDGER),
            [format!("{SCRIPTS_DIR}/list.py")]
        );
    }
    #[test]
    fn the_root_ledger_has_no_script_named_like_a_live_box() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scripts = root.join(SCRIPTS_DIR);
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("frictions.py"), "print(1)\n").unwrap();
        std::fs::write(scripts.join("hello.py"), "print(1)\n").unwrap();
        let ledger = root.join("docs/trackers/ledgers/frictions");
        std::fs::create_dir_all(&ledger).unwrap();
        std::fs::write(ledger.join("readme.md"), "---\ntitle: F\n---\n").unwrap();
        let names = |list: Vec<Verb>| list.into_iter().map(|v| v.name).collect::<Vec<_>>();
        assert_eq!(names(verbs(root, Some(ROOT_LEDGER))), ["hello"]);
        assert!(script(root, Some(ROOT_LEDGER), "frictions").is_none());
        assert!(script(root, Some(ROOT_LEDGER), "hello").is_some());
        // The root box itself lists every root script, as before.
        assert_eq!(names(verbs(root, None)), ["frictions", "hello"]);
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
    fn the_whole_docstring_is_read_and_dedented() {
        assert_eq!(
            docstring("\"\"\"File one finding.\n\nMore text.\n  Indented.\n\"\"\"\nimport os\n"),
            "File one finding.\n\nMore text.\n  Indented."
        );
        // The shebang, the blank line and the opening-line indent do not matter; the common
        // indent of the rest is removed, as `inspect.cleandoc` does.
        assert_eq!(
            docstring(
                "#!/usr/bin/env python3\n\n'''\n    Opens it.\n      Deeper.\n    Done.\n    '''\n"
            ),
            "Opens it.\n  Deeper.\nDone."
        );
        assert_eq!(docstring("\"\"\"One line.\"\"\"\n"), "One line.");
        assert_eq!(docstring("\"One line.\"\n"), "One line.");
        assert_eq!(docstring("r\"\"\"Raw.\n\"\"\"\n"), "Raw.");
    }

    #[test]
    fn no_first_statement_docstring_means_an_empty_whole_docstring() {
        assert_eq!(docstring(""), "");
        assert_eq!(docstring("import os\n\"\"\"late\"\"\"\n"), "");
        assert_eq!(docstring("\"\"\"\n\"\"\"\n"), "");
        // Unterminated: the rest of the file is code, not a description.
        assert_eq!(docstring("\"\"\"Opens\nimport os\n"), "");
    }

    #[test]
    fn verbs_are_py_files_sorted_by_stem() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(".codescout/box/scripts/l");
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

    #[test]
    fn verbs_leave_out_core_names_and_shadowed_names_the_scripts_that_never_run() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(".codescout/box/scripts/l");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["check", "list", "note", "show"] {
            std::fs::write(dir.join(format!("{name}.py")), "").unwrap();
        }
        let names: Vec<String> = verbs(d.path(), Some("l"))
            .into_iter()
            .map(|v| v.name)
            .collect();
        assert_eq!(names, ["note"]);
        // `check.py` runs after the core `check`, so it is not shadowed.
        assert_eq!(
            shadowed(d.path(), "l"),
            [
                ".codescout/box/scripts/l/list.py",
                ".codescout/box/scripts/l/show.py"
            ]
        );
        assert_eq!(
            script(d.path(), Some("l"), "check").map(|v| v.name),
            Some("check".to_string())
        );
        assert!(shadowed(d.path(), "../l").is_empty());
    }
    #[test]
    fn script_returns_none_for_a_name_that_never_runs_a_script() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(".codescout/box/scripts/l");
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "add", "check", "close", "edit", "end", "find", "help", "list", "now", "promote",
            "show", "note",
        ] {
            std::fs::write(dir.join(format!("{name}.py")), "").unwrap();
        }
        for name in [
            "add", "close", "edit", "end", "find", "help", "list", "now", "promote", "show",
        ] {
            assert!(
                script(d.path(), Some("l"), name).is_none(),
                "{name}.py never runs, so `script` must not return it"
            );
        }
        // `check.py` runs after the core `check`, and an own verb is found as before.
        assert!(script(d.path(), Some("l"), "check").is_some());
        assert!(script(d.path(), Some("l"), "note").is_some());
        // `shadowed` still sees every file that never runs.
        assert_eq!(shadowed(d.path(), "l").len(), 10);
    }
}
