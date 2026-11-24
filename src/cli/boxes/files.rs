//! The files of an entry: the local files a box keeps beside its entries.
//!
//! A `.hidden/` folder of a box is never committed; the repository's `.gitignore` says so, and git
//! is the judge of whether it does.

use std::io::Write;
use std::path::Path;

use super::batch::git;

/// The line that keeps the `.hidden/` folders of every box out of a commit.
const HIDDEN_LINE: &str = ".hidden/";

/// Whether git ignores the `.hidden/` folder of the collection at `collection_dir` (relative to
/// `root`). Git decides, so a pattern written another way (`**/.hidden`) counts; a git that cannot
/// run answers false.
// Consumed by the attach and check verbs of the later tasks of the files plan.
#[allow(dead_code)]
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
    let mut text = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    text.extend_from_slice(HIDDEN_LINE.as_bytes());
    text.push(b'\n');
    let mut file = std::fs::File::create(&path)?;
    file.write_all(&text)?;
    Ok(true)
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
}
