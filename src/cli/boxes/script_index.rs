//! The index of the scripts of a collection: `scripts/index.md`.
//!
//! A collection may keep scripts that are not verbs (`.ts`, `.sh`, ...) in its `scripts/` folder. It
//! then lists them in `scripts/index.md`, one line each: ``- `name.ext`: what it does. Run: `cmd`.``
//! The check compares the index with the folder; the open view points to it. A `.py` file directly
//! in `scripts/` is a verb and is not listed. These rules read text and files only.

use std::path::{Component, Path};

use super::names::{is_root_ledger, scripts_rel};
use crate::librarian::lifecycle::address::Address;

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
