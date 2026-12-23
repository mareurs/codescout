//! The index of the scripts of a collection: `scripts/index.md`.
//!
//! A collection may keep scripts that are not verbs (`.ts`, `.sh`, ...) in its `scripts/` folder. It
//! then lists them in `scripts/index.md`, one line each: ``- `name.ext`: what it does. Run: `cmd`.``
//! The check compares the index with the folder; the open view points to it. A `.py` file directly
//! in `scripts/` is a verb and is not listed. The scripts among the files of the entries are
//! counted here too ([`entry_scripts`]). These rules read text and files only.

use std::path::{Component, Path};

use super::files::walk_files;
use super::names::{is_root_ledger, scripts_rel};
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::layout::FILES_DIR;

/// The name of the index, in the `scripts/` folder of a collection.
pub const INDEX: &str = "index.md";

/// The extensions of a script that is not a verb (ASCII case ignored).
const SCRIPT_EXTENSIONS: [&str; 5] = ["ts", "js", "mjs", "cjs", "sh"];

/// The file names of the scripts directly in `dir`, sorted: regular files with one of the
/// [`SCRIPT_EXTENSIONS`]. A subfolder (tests, modules, data), a `.py` verb, the index and a file
/// of another extension are not scripts.
pub fn scripts_in(dir: &Path) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = read
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_str()?;
            if !SCRIPT_EXTENSIONS
                .iter()
                .any(|x| x.eq_ignore_ascii_case(ext))
            {
                return None;
            }
            if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                return None;
            }
            e.file_name().into_string().ok()
        })
        .collect();
    out.sort();
    out
}

/// The names the lines of the index form list, in order: a line that starts (after trimming) with
/// ``- ` `` lists the text up to the next backtick.
pub fn listed(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("- `")?;
            let (name, _) = rest.split_once('`')?;
            (!name.is_empty()).then(|| name.to_string())
        })
        .collect()
}

/// The repo-relative path of the index of `address` and the number of names it lists, when the
/// index exists and can be read.
pub fn summary(root: &Path, address: &Address) -> Option<(String, usize)> {
    if is_root_ledger(address) {
        return None;
    }
    let path = format!("{}/{INDEX}", scripts_rel(Some(address)));
    let text = std::fs::read_to_string(root.join(&path)).ok()?;
    Some((path, listed(&text).len()))
}

/// The scripts below `files/<entry-key>/`, at any depth, in the collection folder `collection_dir`
/// (git is not asked, so an ignored script counts), and the number of entries that hold one; `None` without a
/// script. A script is a `.py` file or one with a [`SCRIPT_EXTENSIONS`] extension; a file in a
/// `tests` or `__pycache__` folder of its entry is none. `.hidden/` is not read.
pub fn entry_scripts(root: &Path, collection_dir: &str) -> Option<(usize, usize)> {
    let read = std::fs::read_dir(root.join(collection_dir).join(FILES_DIR)).ok()?;
    let (mut scripts, mut entries) = (0, 0);
    for entry in read.flatten() {
        let top = entry.path();
        let held = walk_files(top.clone())
            .iter()
            .filter(|f| f.path.strip_prefix(&top).is_ok_and(is_entry_script))
            .count();
        scripts += held;
        entries += usize::from(held > 0);
    }
    (scripts > 0).then_some((scripts, entries))
}

/// Whether the file at `below`, a path relative to its entry folder, is a script of the entry.
fn is_entry_script(below: &Path) -> bool {
    let is_script = below.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        std::iter::once("py")
            .chain(SCRIPT_EXTENSIONS)
            .any(|x| x.eq_ignore_ascii_case(e))
    });
    let aside = below.parent().is_some_and(|dir| {
        dir.components()
            .any(|c| matches!(c.as_os_str().to_str(), Some("tests" | "__pycache__")))
    });
    is_script && !aside
}

/// Whether a listed `name` stays inside the `scripts/` folder: not absolute, no `..` part.
fn stays_inside(name: &str) -> bool {
    let p = Path::new(name);
    !p.is_absolute() && !p.components().any(|c| matches!(c, Component::ParentDir))
}

/// The findings of the scripts index of `address`.
pub fn problems(root: &Path, address: &Address) -> Vec<String> {
    if is_root_ledger(address) {
        return Vec::new();
    }
    let rel = scripts_rel(Some(address));
    let dir = root.join(&rel);
    let index_rel = format!("{rel}/{INDEX}");
    let scripts = scripts_in(&dir);
    let bytes = match std::fs::read(dir.join(INDEX)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if scripts.is_empty() {
                return Vec::new();
            }
            return vec![format!(
                "{rel}: holds {} and no scripts/index.md; add {index_rel} with one line per script: - `name.ext`: what it does. Run: `<command>`.",
                if scripts.len() == 1 { "1 script".to_string() } else { format!("{} scripts", scripts.len()) }
            )];
        }
        Err(e) => return vec![format!("{index_rel}: not read: {e}")],
    };
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => return vec![format!("{index_rel}: not read: {e}")],
    };
    let names = listed(&text);
    let mut out: Vec<String> = scripts
        .iter()
        .filter(|s| !names.contains(s))
        .map(|s| {
            format!(
                "{rel}/{s}: no line in {index_rel}; add - `{s}`: what it does. Run: `<command>`."
            )
        })
        .collect();
    out.extend(
        names
            .iter()
            .filter(|n| !stays_inside(n) || !dir.join(n).is_file())
            .map(|n| {
                format!("{index_rel}: lists {n}, which is not in {rel}/; remove the line or restore the file")
            }),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::identity::key::Key;

    fn addr() -> Address {
        Address {
            box_key: Key::parse("l").unwrap(),
            collection: crate::librarian::lifecycle::address::CollectionPath::single(
                Key::parse("l").unwrap(),
            ),
        }
    }

    /// An empty repository with the folder `docs/boxes/l/l/scripts/`.
    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("docs/boxes/l/l/scripts")).unwrap();
        d
    }

    fn put(d: &tempfile::TempDir, rel: &str, bytes: &[u8]) {
        let p = d.path().join("docs/boxes/l/l/scripts").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    const PATH: &str = "docs/boxes/l/l/scripts";

    #[test]
    fn scripts_in_takes_the_five_extensions_and_leaves_the_rest() {
        let d = repo();
        for f in [
            "a.ts",
            "b.js",
            "c.mjs",
            "d.cjs",
            "e.sh",
            "F.SH",
            "x.py",
            "schema.json",
            "index.md",
            "tests/t.sh",
            "__pycache__/y.sh",
        ] {
            put(&d, f, b"x");
        }
        assert_eq!(
            scripts_in(&d.path().join(PATH)),
            ["F.SH", "a.ts", "b.js", "c.mjs", "d.cjs", "e.sh"]
        );
    }

    #[test]
    fn listed_reads_the_index_form_with_crlf() {
        let text =
            "# Index\r\n- `a.ts`: does a. Run: `node a.ts`.\r\nprose\r\n- `sub/b.sh`: b.\r\n";
        assert_eq!(listed(text), ["a.ts", "sub/b.sh"]);
    }

    #[test]
    fn a_script_without_a_line_is_a_problem() {
        let d = repo();
        put(&d, "a.ts", b"x");
        put(&d, "index.md", b"# Index\n");
        let p = problems(d.path(), &addr());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("docs/boxes/l/l/scripts/a.ts"), "{p:?}");
        assert!(p[0].contains("scripts/index.md"), "{p:?}");
    }

    #[test]
    fn a_line_for_a_missing_file_is_a_problem() {
        let d = repo();
        put(&d, "index.md", b"- `gone.sh`: gone. Run: `sh gone.sh`.\n");
        let p = problems(d.path(), &addr());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("gone.sh"), "{p:?}");
    }

    #[test]
    fn scripts_and_no_index_is_one_problem() {
        let d = repo();
        put(&d, "a.ts", b"x");
        put(&d, "b.sh", b"x");
        let p = problems(d.path(), &addr());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("no scripts/index.md"), "{p:?}");
    }

    #[test]
    fn only_verbs_tests_and_data_is_clean() {
        let d = repo();
        put(&d, "fix.py", b"\"\"\"Fix.\"\"\"\n");
        put(&d, "tests/test_fix.py", b"x");
        put(&d, "schema.json", b"{}");
        assert!(problems(d.path(), &addr()).is_empty());
        assert_eq!(summary(d.path(), &addr()), None);
    }

    #[test]
    fn an_index_may_name_a_file_in_a_subfolder() {
        let d = repo();
        put(&d, "sub/run.sh", b"x");
        put(
            &d,
            "index.md",
            b"- `sub/run.sh`: runs. Run: `sh sub/run.sh`.\n",
        );
        assert!(problems(d.path(), &addr()).is_empty());
        // A real file one level above scripts/: a `..` name must not reach it.
        std::fs::write(d.path().join("docs/boxes/l/l/x.sh"), b"x").unwrap();
        put(&d, "index.md", b"- `../x.sh`: outside. Run: `sh x.sh`.\n");
        let p = problems(d.path(), &addr());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("../x.sh"), "{p:?}");
        // An absolute path to a real file must not pass either.
        let abs = d.path().join(PATH).join("sub/run.sh");
        let line = format!("- `{}`: absolute. Run: `sh run.sh`.\n", abs.display());
        put(&d, "index.md", line.as_bytes());
        let p = problems(d.path(), &addr());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("which is not in"), "{p:?}");
    }

    /// Write a file below the collection folder `docs/boxes/l/l`.
    fn put_in_collection(d: &tempfile::TempDir, rel: &str) {
        let p = d.path().join("docs/boxes/l/l").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    // mutation: count a test, a data file, a hidden file or a file of no entry; count an entry once
    // per script.
    #[test]
    fn entry_scripts_counts_scripts_and_the_entries_that_hold_them() {
        let d = repo();
        for f in [
            "files/one/a.py",
            "files/one/B.SH",
            "files/one/deep/er/c.mjs",
            "files/two/d.ts",
            // Not counted:
            "files/one/tests/test_a.py",
            "files/one/deep/tests/t.sh",
            "files/one/__pycache__/a.py",
            "files/one/data.json",
            "files/data-only/rows.csv",
            "files/loose.py",
            ".hidden/three/e.py",
            "scripts/verb.py",
        ] {
            put_in_collection(&d, f);
        }
        assert_eq!(entry_scripts(d.path(), "docs/boxes/l/l"), Some((4, 2)));
    }

    // The folder names that leave a file out are read below the entry, not in the path to it.
    #[test]
    fn an_entry_or_a_repository_named_tests_still_counts() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("tests");
        let entry = root.join("docs/boxes/l/l/files/tests");
        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(entry.join("a.py"), b"x").unwrap();
        assert_eq!(entry_scripts(&root, "docs/boxes/l/l"), Some((1, 1)));
    }

    #[test]
    fn entry_scripts_is_none_without_a_script() {
        let d = repo();
        assert_eq!(entry_scripts(d.path(), "docs/boxes/l/l"), None);
        put_in_collection(&d, "files/one/data.json");
        assert_eq!(entry_scripts(d.path(), "docs/boxes/l/l"), None);
    }

    // `show` lists the files of an entry folder that is a link, so the count follows it too.
    #[cfg(unix)]
    #[test]
    fn an_entry_folder_that_is_a_link_counts() {
        let d = repo();
        put_in_collection(&d, "elsewhere/a.py");
        let files = d.path().join("docs/boxes/l/l/files");
        std::fs::create_dir_all(&files).unwrap();
        std::os::unix::fs::symlink("../elsewhere", files.join("one")).unwrap();
        assert_eq!(entry_scripts(d.path(), "docs/boxes/l/l"), Some((1, 1)));
    }

    #[test]
    fn an_unreadable_index_is_one_problem() {
        let d = repo();
        put(&d, "a.ts", b"x");
        put(&d, "index.md", &[0xff, 0xfe]);
        let p = problems(d.path(), &addr());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("docs/boxes/l/l/scripts/index.md"), "{p:?}");
        assert!(!p[0].contains("a.ts"), "{p:?}");
    }

    #[test]
    fn summary_counts_the_listed_names() {
        let d = repo();
        put(
            &d,
            "index.md",
            b"- `a.ts`: a. Run: `node a.ts`.\n- `b.sh`: b. Run: `sh b.sh`.\n",
        );
        assert_eq!(
            summary(d.path(), &addr()),
            Some(("docs/boxes/l/l/scripts/index.md".to_string(), 2))
        );
    }
}
