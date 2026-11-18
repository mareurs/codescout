//! Commit the new entries of a verb run, by a private git index.
//!
//! The dispatcher calls this after a verb exits 0 (spec § 6). It commits only when every condition
//! holds, and builds the commit from a private index that holds `HEAD` plus the created files and
//! nothing else, so another session's staged or dirty path can never ride along. Hooks run; there
//! is no way around them here. Nothing is sent to a remote.
//!
//! The only variable added to a `git` child is `GIT_INDEX_FILE`, on the private-index commands.
//! The environment is not cleared and no interpreter variable is exported.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Output};

use anyhow::{Context, Result};

use super::run_verb::VerbRun;
use crate::librarian::lifecycle::schema::CollectionSchema;

/// What the commit step did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitOutcome {
    /// The new entries are in `HEAD` (commit `sha`) and clean in the shared index.
    Committed { sha: String, paths: Vec<String> },
    /// A condition failed, so nothing was committed and nothing changed. `paths` are the files the
    /// verb reported, deduplicated, for the session to commit itself.
    NotCommitted { reason: String, paths: Vec<String> },
    /// A commit was attempted and `git` refused it (a hook said no, for one). The files stay in the
    /// working tree, `HEAD` and the shared index are as before. The dispatcher exits non-zero.
    Failed { reason: String, paths: Vec<String> },
}

/// `git` run in the repository at `root`. `set` and `unset` adjust the child's environment; the
/// production value has neither, the tests use them to keep a machine's own git configuration out.
struct Git<'a> {
    root: &'a Path,
    set: Vec<(OsString, OsString)>,
    unset: Vec<OsString>,
}

impl Git<'_> {
    /// Run `git -C <root> <args>`; `index` becomes `GIT_INDEX_FILE`. An error is a failure to start.
    fn run(&self, args: &[&str], index: Option<&Path>) -> Result<Output> {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(self.root).args(args);
        for (k, v) in &self.set {
            cmd.env(k, v);
        }
        for k in &self.unset {
            cmd.env_remove(k);
        }
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        cmd.output().context("cannot run git")
    }

    fn succeeds(&self, args: &[&str], index: Option<&Path>) -> Result<bool> {
        Ok(self.run(args, index)?.status.success())
    }
}

/// What `git` said, stdout then stderr, trimmed: the hook's output is in there.
fn said(out: &Output) -> String {
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    text.trim().to_string()
}

/// Why `path` cannot be committed as a new entry of the box folder `dir`, or `None`.
fn refusal(root: &Path, dir: &str, path: &str, before: &BTreeSet<String>) -> Option<String> {
    let clean = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    if !clean {
        return Some(format!("{path} is not a clean repo-relative path"));
    }
    if !path.starts_with(&format!("{dir}/")) {
        return Some(format!("{path} is outside the box folder {dir}"));
    }
    if before.contains(path) {
        return Some(format!("{path} existed before the verb ran"));
    }
    match std::fs::symlink_metadata(root.join(path)) {
        Err(_) => Some(format!("{path} does not exist")),
        Ok(meta) if meta.file_type().is_symlink() => Some(format!("{path} is a symbolic link")),
        Ok(meta) if !meta.is_file() => Some(format!("{path} is not a regular file")),
        Ok(_) => None,
    }
}

/// The commit message: the subject, then one line per entry key (the file stem).
fn message(key: &str, verb: &str, paths: &[String]) -> String {
    let n = paths.len();
    let noun = if n == 1 { "entry" } else { "entries" };
    let keys: Vec<&str> = paths
        .iter()
        .map(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            name.strip_suffix(".md").unwrap_or(name)
        })
        .collect();
    format!(
        "docs(trackers): {key}: {verb} filed {n} {noun}\n\n{}\n",
        keys.join("\n")
    )
}

/// Commit the files `run` created, when every condition of spec § 6 holds. `dir` is the box folder
/// (repo-relative). See the module doc.
pub fn commit_new_entries(
    root: &Path,
    dir: &str,
    schema: &CollectionSchema,
    key: &str,
    verb: &str,
    run: &VerbRun,
) -> Result<CommitOutcome> {
    let git = Git {
        root,
        set: Vec::new(),
        unset: Vec::new(),
    };
    commit_with(&git, dir, schema, key, verb, run)
}

fn commit_with(
    git: &Git,
    dir: &str,
    schema: &CollectionSchema,
    key: &str,
    verb: &str,
    run: &VerbRun,
) -> Result<CommitOutcome> {
    let mut paths: Vec<String> = Vec::new();
    for p in &run.created {
        if !paths.contains(p) {
            paths.push(p.clone());
        }
    }
    let no = |reason: String, paths: &[String]| {
        Ok(CommitOutcome::NotCommitted {
            reason,
            paths: paths.to_vec(),
        })
    };

    if !schema.commit_new_entries {
        return no(
            "the box's readme does not say commit: new-entries".into(),
            &paths,
        );
    }
    let veto = git.run(&["config", "--get", "codescout.boxCommit"], None)?;
    let value = String::from_utf8_lossy(&veto.stdout).trim().to_lowercase();
    if matches!(value.as_str(), "false" | "no" | "off" | "0") {
        return no(
            "git config codescout.boxCommit forbids it in this checkout".into(),
            &paths,
        );
    }
    if paths.is_empty() {
        return no("the verb created no file".into(), &paths);
    }
    for p in &paths {
        if let Some(why) = refusal(git.root, dir, p, &run.before) {
            return no(why, &paths);
        }
    }
    if !git.succeeds(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], None)? {
        return no(
            "HEAD does not resolve: no commit yet, or not a git repository".into(),
            &paths,
        );
    }
    for p in &paths {
        if git.succeeds(&["cat-file", "-e", &format!("HEAD:./{p}")], None)? {
            return no(format!("{p} is already in HEAD"), &paths);
        }
    }

    // The private index lives in a folder of its own outside the repository, so git creates it.
    let scratch = tempfile::tempdir().context("cannot create the private index folder")?;
    let index = scratch.path().join("index");
    let step = |args: &[&str]| -> Result<Output> { git.run(args, Some(&index)) };

    let read = step(&["read-tree", "HEAD"])?;
    if !read.status.success() {
        return no(
            format!("git read-tree HEAD failed: {}", said(&read)),
            &paths,
        );
    }
    let mut add = vec!["update-index", "--add", "--"];
    add.extend(paths.iter().map(String::as_str));
    let staged = step(&add)?;
    if !staged.status.success() {
        return no(
            format!(
                "git update-index in the private index failed: {}",
                said(&staged)
            ),
            &paths,
        );
    }
    let committed = step(&["commit", "-m", &message(key, verb, &paths)])?;
    if !committed.status.success() {
        return Ok(CommitOutcome::Failed {
            reason: format!("git commit refused: {}", said(&committed)),
            paths,
        });
    }

    let head = git.run(&["rev-parse", "HEAD"], None)?;
    let sha = String::from_utf8_lossy(&head.stdout).trim().to_string();
    // The commit stands. The shared index gets the same entries so `git status` shows them clean;
    // when that fails the commit is not undone, the session is told.
    let shared = git.run(&add, None)?;
    if !shared.status.success() {
        eprintln!(
            "warning: committed {sha}, but the shared index could not be updated ({}); \
             run git update-index --add on the committed paths",
            said(&shared)
        );
    }
    Ok(CommitOutcome::Committed { sha, paths })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection;
    use std::os::unix::fs::PermissionsExt;

    const DIR: &str = "docs/trackers/ledgers/l";

    fn readme(commit: bool) -> String {
        let line = if commit { "commit: new-entries\n" } else { "" };
        format!(
            "---\ntitle: L\nentry_kinds: [f]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\n{line}---\n"
        )
    }

    /// A temporary git repository with one commit, a real `git`, its own identity and hooks folder,
    /// and a scratch home so no global git configuration or ignore file reaches the child.
    struct T {
        repo: tempfile::TempDir,
        home: tempfile::TempDir,
    }

    impl T {
        fn git(&self) -> Git<'_> {
            Git {
                root: self.repo.path(),
                set: vec![
                    ("HOME".into(), self.home.path().into()),
                    ("XDG_CONFIG_HOME".into(), self.home.path().into()),
                    ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ],
                unset: vec![
                    "GIT_DIR".into(),
                    "GIT_INDEX_FILE".into(),
                    "GIT_WORK_TREE".into(),
                ],
            }
        }

        fn g(&self, args: &[&str]) -> String {
            let out = self.git().run(args, None).unwrap();
            assert!(out.status.success(), "git {args:?}: {}", said(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }

        fn write(&self, rel: &str, text: &str) {
            let p = self.repo.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn schema(&self) -> CollectionSchema {
            let loaded = load_collection(self.repo.path(), "l").unwrap();
            loaded.tree.collections[0].schema.clone()
        }

        fn commit(&self, paths: &[&str], before: &[&str]) -> CommitOutcome {
            let run = VerbRun {
                code: 0,
                created: paths.iter().map(|p| p.to_string()).collect(),
                before: before.iter().map(|p| p.to_string()).collect(),
            };
            commit_with(&self.git(), DIR, &self.schema(), "l", "file", &run).unwrap()
        }

        /// `HEAD` and the shared index, to compare before and after.
        fn state(&self) -> (String, String) {
            (self.g(&["rev-parse", "HEAD"]), self.g(&["ls-files", "-s"]))
        }
    }

    fn repo(commit: bool) -> T {
        let t = T {
            repo: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
        };
        t.g(&["init", "-q", "-b", "main"]);
        t.g(&["config", "user.name", "t"]);
        t.g(&["config", "user.email", "t@example.com"]);
        t.g(&["config", "commit.gpgsign", "false"]);
        let hooks = t.repo.path().join(".git/hooks");
        t.g(&["config", "core.hooksPath", hooks.to_str().unwrap()]);
        t.write(&format!("{DIR}/readme.md"), &readme(commit));
        t.write(&format!("{DIR}/old.md"), "old\n");
        t.write("other.txt", "one\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "first"]);
        t
    }

    fn new_entry(t: &T, name: &str) -> String {
        let rel = format!("{DIR}/{name}");
        t.write(&rel, "---\nentry_kind: f\n---\n");
        rel
    }

    fn not_committed(o: CommitOutcome) -> String {
        match o {
            CommitOutcome::NotCommitted { reason, .. } => reason,
            other => panic!("expected NotCommitted, got {other:?}"),
        }
    }

    #[test]
    fn it_commits_one_new_entry_and_nothing_else() {
        let t = repo(true);
        t.write("peer.txt", "peer\n");
        t.g(&["add", "peer.txt"]);
        t.write("other.txt", "two\n");
        let entry = new_entry(&t, "2026-11-18-first.md");

        let out = t.commit(&[&entry], &[]);
        let CommitOutcome::Committed { sha, paths } = out else {
            panic!("{out:?}");
        };
        assert_eq!(paths, std::slice::from_ref(&entry));
        assert_eq!(sha, t.g(&["rev-parse", "HEAD"]));
        assert_eq!(t.g(&["show", "--name-only", "--format=", "HEAD"]), entry);
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "peer.txt");
        assert_eq!(t.g(&["diff", "--name-only"]), "other.txt");
        assert_eq!(t.g(&["status", "--porcelain", "--", &entry]), "");
        assert_eq!(
            t.g(&["log", "-1", "--format=%B"]),
            "docs(trackers): l: file filed 1 entry\n\n2026-11-18-first"
        );
    }

    #[test]
    fn it_does_not_commit_without_the_key() {
        let t = repo(false);
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(reason.contains("commit: new-entries"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn it_does_not_commit_under_the_veto() {
        for value in ["false", "False"] {
            let t = repo(true);
            t.g(&["config", "codescout.boxCommit", value]);
            let entry = new_entry(&t, "n.md");
            let before = t.state();
            let reason = not_committed(t.commit(&[&entry], &[]));
            assert!(reason.contains("boxCommit"), "{reason}");
            assert_eq!(t.state(), before);
        }
        // Any other value is no veto.
        let t = repo(true);
        t.g(&["config", "codescout.boxCommit", "true"]);
        let entry = new_entry(&t, "n.md");
        assert!(matches!(
            t.commit(&[&entry], &[]),
            CommitOutcome::Committed { .. }
        ));
    }

    #[test]
    fn it_does_not_commit_a_file_that_existed_before() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        let reason = not_committed(t.commit(&[&entry], &[&entry]));
        assert!(reason.contains("existed before"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn it_does_not_commit_a_path_already_in_head() {
        let t = repo(true);
        t.write(&format!("{DIR}/old.md"), "changed\n");
        let before = t.state();
        let reason = not_committed(t.commit(&[&format!("{DIR}/old.md")], &[]));
        assert!(reason.contains("already in HEAD"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn it_does_not_commit_a_path_outside_the_box() {
        let t = repo(true);
        t.write("docs/other/x.md", "x\n");
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        let reason = not_committed(t.commit(&["docs/other/x.md", &entry], &[]));
        assert!(reason.contains("outside the box folder"), "{reason}");
        assert_eq!(t.state(), before);
        // A sibling folder that merely starts with the box folder's name is outside too.
        t.write(&format!("{DIR}2/x.md"), "x\n");
        let reason = not_committed(t.commit(&[&format!("{DIR}2/x.md")], &[]));
        assert!(reason.contains("outside the box folder"), "{reason}");
    }

    #[test]
    fn a_path_that_is_not_clean_is_refused() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let absolute = t.repo.path().join(&entry).to_string_lossy().into_owned();
        let before = t.state();
        for bad in [
            format!("./{entry}"),
            format!("{DIR}/../l/n.md"),
            absolute,
            format!("{DIR}//n.md"),
            format!("{DIR}/"),
        ] {
            let reason = not_committed(t.commit(&[&bad], &[]));
            assert!(
                reason.contains("clean repo-relative path"),
                "{bad}: {reason}"
            );
        }
        assert_eq!(t.state(), before);
    }

    #[test]
    fn a_symbolic_link_is_refused_and_so_is_a_missing_file() {
        let t = repo(true);
        let target = new_entry(&t, "real.md");
        let link = format!("{DIR}/link.md");
        std::os::unix::fs::symlink("real.md", t.repo.path().join(&link)).unwrap();
        let before = t.state();
        let reason = not_committed(t.commit(&[&link], &[]));
        assert!(reason.contains("symbolic link"), "{reason}");
        let reason = not_committed(t.commit(&[&target, &format!("{DIR}/ghost.md")], &[]));
        assert!(reason.contains("does not exist"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn an_empty_list_is_not_committed() {
        let t = repo(true);
        let reason = not_committed(t.commit(&[], &[]));
        assert!(reason.contains("no file"), "{reason}");
    }

    #[test]
    fn a_repository_without_a_commit_is_not_committed() {
        let t = T {
            repo: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
        };
        t.g(&["init", "-q", "-b", "main"]);
        t.write(&format!("{DIR}/readme.md"), &readme(true));
        let entry = new_entry(&t, "n.md");
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(reason.contains("HEAD does not resolve"), "{reason}");
        assert_eq!(t.g(&["ls-files"]), "");
    }

    #[test]
    fn a_duplicate_line_is_one_entry() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let out = t.commit(&[&entry, &entry], &[]);
        let CommitOutcome::Committed { paths, .. } = out else {
            panic!("{out:?}");
        };
        assert_eq!(paths, [entry]);
        assert!(t
            .g(&["log", "-1", "--format=%s"])
            .ends_with("filed 1 entry"));
    }

    #[test]
    fn two_entries_are_named_one_per_line() {
        let t = repo(true);
        let a = new_entry(&t, "a.md");
        let b = new_entry(&t, "b.md");
        t.commit(&[&a, &b], &[]);
        assert_eq!(
            t.g(&["log", "-1", "--format=%B"]),
            "docs(trackers): l: file filed 2 entries\n\na\nb"
        );
    }

    #[test]
    fn a_failing_hook_leaves_the_files_and_the_index() {
        let t = repo(true);
        let hook = t.repo.path().join(".git/hooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\necho nope\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        t.write("peer.txt", "peer\n");
        t.g(&["add", "peer.txt"]);
        let entry = new_entry(&t, "n.md");
        let before = t.state();

        let out = t.commit(&[&entry], &[]);
        let CommitOutcome::Failed { reason, paths } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("nope"), "{reason}");
        assert_eq!(paths, std::slice::from_ref(&entry));
        assert!(t.repo.path().join(&entry).is_file());
        assert_eq!(t.state(), before);
        assert_eq!(
            t.g(&["status", "--porcelain", "--", &entry]),
            format!("?? {entry}")
        );
    }

    #[test]
    fn a_shared_index_that_cannot_be_updated_does_not_undo_the_commit() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        // A stale lock makes every write of the shared index fail; the private index is elsewhere.
        std::fs::write(t.repo.path().join(".git/index.lock"), "").unwrap();
        let out = t.commit(&[&entry], &[]);
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["show", "--name-only", "--format=", "HEAD"]), entry);
    }

    #[test]
    fn nothing_in_this_module_pushes() {
        // Built at run time so this test's own text holds no such literal.
        let needle = concat!("\"pu", "sh\"");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli/boxes");
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains(needle), "{} names a push", path.display());
                seen += 1;
            }
        }
        assert!(seen >= 4, "the scan found only {seen} files");
    }
}
