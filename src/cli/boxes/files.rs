//! The files of an entry: the local files a box keeps beside its entries.
//!
//! A `.hidden/` folder of a box is never committed; the repository's `.gitignore` says so, and git
//! is the judge of whether it does.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::batch::git;
use super::record::commit_line;
use super::write::Refusal;
use crate::librarian::lifecycle::layout::{FILES_DIR, HIDDEN_DIR};
use crate::memory::intent::boxes::LinkedWorktree;

/// The line that keeps the `.hidden/` folders of every box out of a commit.
const HIDDEN_LINE: &str = ".hidden/";

/// Whether git ignores the `.hidden/` folder of the collection at `collection_dir` (relative to
/// `root`). Git decides, so a pattern written another way (`**/.hidden`) counts; a git that cannot
/// run answers false.
pub(super) fn hidden_is_ignored(root: &Path, collection_dir: &str) -> bool {
    let dir = collection_dir.trim_matches('/');
    let probe = if dir.is_empty() {
        format!("{HIDDEN_LINE}probe")
    } else {
        format!("{dir}/{HIDDEN_LINE}probe")
    };
    git(root)
        .args(["check-ignore", "-q", "--", &probe])
        .output()
        .is_ok_and(|out| out.status.success())
}

/// Make sure git ignores the `.hidden/` folder of the collection at `collection_dir`. `Ok(true)`:
/// the line `.hidden/` was appended to `<root>/.gitignore` (the file is created when absent, and a
/// newline goes first when it does not end in one); `Ok(false)`: git already ignores the folder.
/// The line goes last, so it wins over a `!.hidden/` before it.
pub(super) fn ensure_hidden_ignored(root: &Path, collection_dir: &str) -> std::io::Result<bool> {
    if hidden_is_ignored(root, collection_dir) {
        return Ok(false);
    }
    let path = root.join(".gitignore");
    let existing = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let mut add = Vec::new();
    if !existing.is_empty() && !existing.ends_with(b"\n") {
        add.push(b'\n');
    }
    add.extend_from_slice(HIDDEN_LINE.as_bytes());
    add.push(b'\n');
    // Append, never rewrite: a failed write keeps the file, and a peer's edit is not undone.
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    file.write_all(&add)?;
    Ok(true)
}

/// A file [`attach`] placed beside an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Attached {
    /// The file, repo-relative.
    pub rel: String,
    /// Below `.hidden/`: never committed.
    pub hidden: bool,
    /// The destination held these bytes already, and nothing was written.
    pub unchanged: bool,
}

/// The files `sources` name, checked before anything is written. A source is absolute, or relative
/// to the current folder, or to `root` when only there it exists (a repo-relative path given with
/// `--project`). Each is a regular file that can be read; a link to a file is its target. A missing
/// path, a folder, a link to a folder, and two sources of one file name with other bytes are
/// refused, naming them. A source given twice, or two of one name and the same bytes, is taken once.
pub(super) fn check_sources(root: &Path, sources: &[String]) -> Result<Vec<PathBuf>, Refusal> {
    let cwd = std::env::current_dir().ok();
    let mut taken: Vec<(&str, PathBuf)> = Vec::new();
    for raw in sources {
        let given = Path::new(raw);
        let exists = |p: &Path| std::fs::symlink_metadata(p).is_ok();
        let path = match &cwd {
            _ if given.is_absolute() => given.to_path_buf(),
            Some(cwd) if exists(&cwd.join(given)) || !exists(&root.join(given)) => cwd.join(given),
            _ => root.join(given),
        };
        let cannot = |why: String| Refusal::new(format!("cannot attach {raw}: {why}"));
        let meta = std::fs::metadata(&path).map_err(|e| {
            cannot(if e.kind() == std::io::ErrorKind::NotFound {
                "no such file".to_string()
            } else {
                e.to_string()
            })
        })?;
        if meta.is_dir() {
            let link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
            return Err(cannot(format!(
                "it is {}; attach the files in it one by one",
                if link {
                    "a link to a folder"
                } else {
                    "a folder"
                }
            )));
        }
        if !meta.is_file() {
            return Err(cannot("it is not a regular file".to_string()));
        }
        std::fs::File::open(&path).map_err(|e| cannot(format!("it cannot be read ({e})")))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| cannot("its file name is not UTF-8".to_string()))?;
        if let Some((first, earlier)) = taken
            .iter()
            .find(|(_, p)| p.file_name().and_then(|n| n.to_str()) == Some(name))
        {
            if same_bytes(earlier, &path).map_err(|e| cannot(e.to_string()))? {
                continue;
            }
            return Err(Refusal {
                reason: format!(
                    "cannot attach {first} and {raw}: both are named {name}, and their bytes differ"
                ),
                hint: Some("rename one of them, then attach both".to_string()),
            });
        }
        taken.push((raw, path));
    }
    Ok(taken.into_iter().map(|(_, p)| p).collect())
}

/// Whether the files `a` and `b` hold the same bytes.
fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    if std::fs::metadata(a)?.len() != std::fs::metadata(b)?.len() {
        return Ok(false);
    }
    Ok(std::fs::read(a)? == std::fs::read(b)?)
}

/// Copy each of `sources` (checked by [`check_sources`]) to
/// `<collection_dir>/files/<entry_key>/<file name>`, or below `.hidden/` when `hidden`. A
/// destination that holds the same bytes is left as it is (`unchanged`); one with other bytes, or
/// one that is no regular file, refuses the call before any copy.
pub(super) fn attach(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &[PathBuf],
    hidden: bool,
) -> Result<Vec<Attached>, Refusal> {
    let dir = collection_dir.trim_matches('/');
    let folder = format!(
        "{dir}{}{}/{entry_key}",
        if dir.is_empty() { "" } else { "/" },
        if hidden { HIDDEN_DIR } else { FILES_DIR }
    );
    let mut plan: Vec<(&PathBuf, Attached)> = Vec::new();
    for src in sources {
        let name = src.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            Refusal::new(format!(
                "cannot attach {}: it has no file name",
                src.display()
            ))
        })?;
        let rel = format!("{folder}/{name}");
        if plan.iter().any(|(_, a)| a.rel == rel) {
            continue;
        }
        let dest = root.join(&rel);
        let other = || Refusal {
            reason: format!(
                "{rel} exists and holds other bytes than {}; nothing is copied",
                src.display()
            ),
            hint: Some(format!(
                "move {rel} away, or attach the file under another name"
            )),
        };
        let unchanged = match std::fs::symlink_metadata(&dest) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(Refusal::new(format!("cannot read {rel}: {e}"))),
            Ok(m) if m.is_file() => {
                if !same_bytes(&dest, src)
                    .map_err(|e| Refusal::new(format!("cannot read {rel}: {e}")))?
                {
                    return Err(other());
                }
                true
            }
            Ok(_) => return Err(other()),
        };
        plan.push((
            src,
            Attached {
                rel,
                hidden,
                unchanged,
            },
        ));
    }
    let mut copied: Vec<&str> = Vec::new();
    for (src, a) in plan.iter().filter(|(_, a)| !a.unchanged) {
        let dest = root.join(&a.rel);
        let done = dest
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(src, &dest).map(|_| ()));
        if let Err(e) = done {
            let before = if copied.is_empty() {
                String::new()
            } else {
                format!(" (copied before it: {})", copied.join(", "))
            };
            return Err(Refusal::new(format!(
                "cannot copy {} to {}: {e}{before}",
                src.display(),
                a.rel
            )));
        }
        copied.push(&a.rel);
    }
    Ok(plan.into_iter().map(|(_, a)| a).collect())
}

/// One line per attached file: `attached: <rel> (committed)` or `(hidden)`, and `(unchanged)`
/// after it when the destination held the bytes already.
pub(super) fn attach_lines(attached: &[Attached]) -> Vec<String> {
    attached
        .iter()
        .map(|a| {
            format!(
                "attached: {} ({}){}",
                a.rel,
                if a.hidden { "hidden" } else { "committed" },
                if a.unchanged { " (unchanged)" } else { "" }
            )
        })
        .collect()
}

/// Make git ignore the `.hidden/` folder of the collection at `collection_dir`
/// ([`ensure_hidden_ignored`]): whether `.gitignore` gained the line, and the note that says what
/// happened (none when git ignored the folder already). A failure is a note.
pub(super) fn ignore_hidden(root: &Path, collection_dir: &str) -> (bool, Option<String>) {
    match ensure_hidden_ignored(root, collection_dir) {
        // A `.gitignore` in a subfolder can override the line of the root one.
        Ok(true) if hidden_is_ignored(root, collection_dir) => (
            true,
            Some(
                "added the line .hidden/ to .gitignore: the local files of a box are never committed"
                    .to_string(),
            ),
        ),
        Ok(true) => (
            true,
            Some(format!(
                "added the line .hidden/ to .gitignore, but git still does not ignore {collection_dir}/.hidden/: a .gitignore in a subfolder overrides it"
            )),
        ),
        Ok(false) => (false, None),
        Err(e) => (
            false,
            Some(format!(
                "could not add the line .hidden/ to .gitignore ({e}); add it, or the local files of a box can be committed"
            )),
        ),
    }
}

/// The refusal of `--attach --hidden` in the linked worktree `wt`: a local file lives in one
/// checkout, and git deletes the worktree's files with it.
pub(super) fn hidden_in_worktree(key: &str, wt: &LinkedWorktree) -> Refusal {
    let slash = crate::util::fs::to_forward_slash;
    let (checkout, main) = (slash(&wt.checkout), slash(&wt.main));
    Refusal {
        reason: format!(
            "`--attach --hidden` keeps a file on this machine only, and the checkout {checkout} is \
             a linked worktree of the main checkout {main}: git deletes the worktree's local files \
             with it"
        ),
        hint: Some(format!(
            "run it in the main checkout: codescout box --project {main} {key} add … --attach F \
             --hidden; without --hidden the file is committed on this branch"
        )),
    }
}

/// What `add --attach` did beside the entry it filed.
pub(super) struct AttachStep {
    pub attached: Vec<Attached>,
    /// `.gitignore` gained the line `.hidden/`.
    pub gitignore: bool,
    /// What happened to the `.gitignore` line, when something did ([`ignore_hidden`]).
    pub note: Option<String>,
    /// Why no file is attached: the copy was refused after the entry was filed.
    pub failed: Option<Refusal>,
}

/// Attach `sources` to the entry `entry_key` of the box folder `collection_dir`: with `hidden`,
/// first make git ignore `.hidden/` ([`ignore_hidden`]), then copy ([`attach`]).
pub(super) fn attach_step(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &[PathBuf],
    hidden: bool,
) -> AttachStep {
    let (gitignore, note) = if hidden {
        ignore_hidden(root, collection_dir)
    } else {
        (false, None)
    };
    let (attached, failed) = match attach(root, collection_dir, entry_key, sources, hidden) {
        Ok(attached) => (attached, None),
        Err(r) => (Vec::new(), Some(r)),
    };
    AttachStep {
        attached,
        gitignore,
        note,
        failed,
    }
}

impl AttachStep {
    /// The files this call wrote below `files/`: a commit or a git line takes them.
    pub(super) fn committed(&self) -> Vec<String> {
        self.attached
            .iter()
            .filter(|a| !a.hidden && !a.unchanged)
            .map(|a| a.rel.clone())
            .collect()
    }

    /// The lines of the answer of `add` to the box `key`, and the keys of its `--json` object: each
    /// file ([`attach_lines`]); when `line_for_files` (a batched box, whose flush records entries
    /// only) the git line of the committed files; then the `.gitignore` note and its git line.
    pub(super) fn answer(
        &self,
        key: &str,
        entry_key: &str,
        line_for_files: bool,
    ) -> (Vec<String>, Map<String, Value>) {
        let mut lines = attach_lines(&self.attached);
        let mut fields = Map::new();
        fields.insert(
            "attached".into(),
            json!(self
                .attached
                .iter()
                .map(|a| json!({"path": a.rel, "hidden": a.hidden, "unchanged": a.unchanged}))
                .collect::<Vec<_>>()),
        );
        let committed = self.committed();
        if line_for_files && !committed.is_empty() {
            let rels: Vec<&str> = committed.iter().map(String::as_str).collect();
            let line = commit_line(key, "attach", entry_key, &rels);
            fields.insert("files_commit".into(), json!(line.as_ref().ok()));
            lines.push(line.unwrap_or_else(|why| why));
        }
        if let Some(note) = &self.note {
            lines.push(note.clone());
            let mut gitignore = json!({"path": ".gitignore", "note": note});
            if self.gitignore {
                let line = commit_line(key, "ignore", ".hidden/", &[".gitignore"]);
                gitignore["commit"] = json!(line.as_ref().ok());
                lines.push(line.unwrap_or_else(|why| why));
            }
            fields.insert("gitignore".into(), gitignore);
        }
        (lines, fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = "docs/trackers/ledgers/bugs";

    /// A real repository: `git check-ignore` needs one.
    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let out = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        // A global excludes file of the developer must not decide these tests: the repository's own
        // configuration points at an empty one.
        let empty = d.path().join(".git").join("empty-excludes");
        std::fs::write(&empty, "").unwrap();
        let out = std::process::Command::new("git")
            .args(["config", "core.excludesFile"])
            .arg(&empty)
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        d
    }

    fn ignore_of(d: &tempfile::TempDir) -> String {
        std::fs::read_to_string(d.path().join(".gitignore")).unwrap()
    }

    #[test]
    fn ensure_appends_the_line_once() {
        let d = repo();
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), ".hidden/\n");
        assert!(!ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), ".hidden/\n");
    }

    #[test]
    fn ensure_puts_the_line_on_its_own_line() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "target").unwrap();
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), "target\n.hidden/\n");
    }

    #[test]
    fn ensure_asks_git_not_the_file() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "*.pdf\n").unwrap();
        assert!(!hidden_is_ignored(d.path(), DIR));
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), "*.pdf\n.hidden/\n");

        let other = repo();
        std::fs::write(other.path().join(".gitignore"), "**/.hidden\n").unwrap();
        assert!(hidden_is_ignored(other.path(), DIR));
        assert!(!ensure_hidden_ignored(other.path(), DIR).unwrap());
        assert_eq!(ignore_of(&other), "**/.hidden\n");
    }

    #[test]
    fn a_negated_hidden_folder_gets_the_line_after_it() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "!.hidden/\n").unwrap();
        assert!(!hidden_is_ignored(d.path(), DIR));
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), "!.hidden/\n.hidden/\n");
        assert!(hidden_is_ignored(d.path(), DIR));
    }

    /// A folder with the files `(name, bytes)`, each given back by its absolute path.
    fn sources(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<String>) {
        let d = tempfile::tempdir().unwrap();
        let paths = files
            .iter()
            .map(|(name, bytes)| {
                let p = d.path().join(name);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, bytes).unwrap();
                p.to_string_lossy().into_owned()
            })
            .collect();
        (d, paths)
    }

    /// Every file below `root`, root-relative and sorted.
    fn files_below(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else {
                    out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn attach_copies_into_files_or_hidden_and_says_where() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let got = attach(root.path(), DIR, "2026-11-24-e", &paths, false).unwrap();
        let rel = format!("{DIR}/files/2026-11-24-e/a.pdf");
        assert_eq!(
            got,
            [Attached {
                rel: rel.clone(),
                hidden: false,
                unchanged: false
            }]
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join(&rel)).unwrap(),
            "A"
        );
        let hidden = attach(root.path(), DIR, "2026-11-24-e", &paths, true).unwrap();
        assert_eq!(hidden[0].rel, format!("{DIR}/.hidden/2026-11-24-e/a.pdf"));
        assert!(hidden[0].hidden);
        assert_eq!(
            attach_lines(&[got[0].clone(), hidden[0].clone()]),
            [
                format!("attached: {rel} (committed)"),
                format!("attached: {DIR}/.hidden/2026-11-24-e/a.pdf (hidden)"),
            ]
        );
    }

    #[test]
    fn attach_of_the_same_bytes_is_unchanged() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        attach(root.path(), DIR, "e", &paths, false).unwrap();
        let dest = root.path().join(format!("{DIR}/files/e/a.pdf"));
        // A read-only destination: a rewrite would fail, so a pass shows it was left alone.
        let mut perms = std::fs::metadata(&dest).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&dest, perms).unwrap();
        let again = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(again[0].unchanged, "{again:?}");
        assert_eq!(
            attach_lines(&again),
            [format!(
                "attached: {DIR}/files/e/a.pdf (committed) (unchanged)"
            )]
        );
    }

    #[test]
    fn attach_of_other_bytes_to_an_existing_name_is_refused_and_copies_nothing() {
        let (_s, src) = sources(&[("first.txt", "1"), ("a.pdf", "new")]);
        let root = tempfile::tempdir().unwrap();
        let held = root.path().join(format!("{DIR}/files/e/a.pdf"));
        std::fs::create_dir_all(held.parent().unwrap()).unwrap();
        std::fs::write(&held, "old").unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let why = attach(root.path(), DIR, "e", &paths, false).unwrap_err();
        assert!(
            why.reason
                .contains(&format!("{DIR}/files/e/a.pdf exists and holds other bytes")),
            "{why:?}"
        );
        assert_eq!(
            files_below(root.path()),
            [format!("{DIR}/files/e/a.pdf")],
            "the first source is not copied either"
        );
        assert_eq!(std::fs::read_to_string(&held).unwrap(), "old");
    }

    #[test]
    fn check_sources_refuses_a_missing_path_a_folder_and_a_link_to_a_folder() {
        let (s, _) = sources(&[("dir/inside.txt", "x")]);
        let root = tempfile::tempdir().unwrap();
        let missing = s.path().join("nope.pdf").to_string_lossy().into_owned();
        let why = check_sources(root.path(), std::slice::from_ref(&missing)).unwrap_err();
        assert!(why.reason.contains(&missing), "{why:?}");
        assert!(why.reason.contains("no such file"), "{why:?}");

        let folder = s.path().join("dir").to_string_lossy().into_owned();
        let why = check_sources(root.path(), std::slice::from_ref(&folder)).unwrap_err();
        assert!(why.reason.contains(&folder), "{why:?}");
        assert!(why.reason.contains("is a folder"), "{why:?}");

        #[cfg(unix)]
        {
            let link = s.path().join("link");
            std::os::unix::fs::symlink(s.path().join("dir"), &link).unwrap();
            let link = link.to_string_lossy().into_owned();
            let why = check_sources(root.path(), std::slice::from_ref(&link)).unwrap_err();
            assert!(why.reason.contains(&link), "{why:?}");
            assert!(why.reason.contains("a link to a folder"), "{why:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_is_copied_as_its_bytes() {
        let (s, src) = sources(&[("real.pdf", "R")]);
        let link = s.path().join("scan.pdf");
        std::os::unix::fs::symlink(&src[0], &link).unwrap();
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &[link.to_string_lossy().into_owned()]).unwrap();
        let got = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert_eq!(
            got[0].rel,
            format!("{DIR}/files/e/scan.pdf"),
            "the name given"
        );
        let dest = root.path().join(&got[0].rel);
        assert!(
            !std::fs::symlink_metadata(&dest)
                .unwrap()
                .file_type()
                .is_symlink(),
            "a regular file, not a link"
        );
        assert_eq!(std::fs::read_to_string(dest).unwrap(), "R");
    }

    #[test]
    fn two_sources_of_one_name_and_other_bytes_are_refused_and_the_same_source_twice_is_one() {
        let (_s, src) = sources(&[("x/a.pdf", "1"), ("y/a.pdf", "2"), ("z/a.pdf", "1")]);
        let root = tempfile::tempdir().unwrap();
        let why = check_sources(root.path(), &[src[0].clone(), src[1].clone()]).unwrap_err();
        assert!(
            why.reason.contains(&src[0]) && why.reason.contains(&src[1]),
            "{why:?}"
        );
        assert!(why.reason.contains("a.pdf"), "{why:?}");
        // The same file twice, or two files of one name and the same bytes: taken once.
        let one = check_sources(
            root.path(),
            &[src[0].clone(), src[0].clone(), src[2].clone()],
        )
        .unwrap();
        assert_eq!(one.len(), 1, "{one:?}");
    }

    #[test]
    fn a_source_path_with_spaces_is_one_file() {
        let (_s, src) = sources(&[("my scans/the scan.pdf", "S")]);
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let got = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert_eq!(got[0].rel, format!("{DIR}/files/e/the scan.pdf"));
        assert_eq!(
            std::fs::read_to_string(root.path().join(&got[0].rel)).unwrap(),
            "S"
        );
    }

    #[test]
    fn a_relative_source_is_read_from_the_root_when_the_current_folder_lacks_it() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("only-at-root-7f3a.txt"), "r").unwrap();
        let paths = check_sources(root.path(), &["only-at-root-7f3a.txt".to_string()]).unwrap();
        assert_eq!(paths, [root.path().join("only-at-root-7f3a.txt")]);
    }
}
