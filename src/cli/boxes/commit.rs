//! Publish box commits from a private Git index and message.
//!
//! The dispatcher calls this after a verb exits 0 (spec § 6). It commits only when every condition
//! holds, and builds the commit from a private index that holds `HEAD` plus the created files and
//! nothing else, so another session's staged or dirty path can never ride along. Hooks run; there
//! is no way around them here. Nothing is sent to a remote.
//!
//! Hooks see the private index and run in the box's checkout.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Output};

use anyhow::{Context, Result};

use super::batch::Blob;
use super::guard::BranchGuard;
use super::run_verb::VerbRun;
use crate::librarian::lifecycle::schema::{CollectionSchema, CommitMode};
use crate::util::git_env::GIT_REDIRECTING_ENV;

/// What the commit step did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitOutcome {
    /// The new entries are in `HEAD` (commit `sha`). The shared index holds them too, or, when the
    /// retry ran out, a warning on stderr names the command that does it. The working tree is as
    /// the verb left it.
    Committed { sha: String, paths: Vec<String> },
    /// A condition failed, so nothing was committed and nothing changed: `HEAD`, the shared index
    /// and the working tree are as before. `paths` are the files the verb reported, deduplicated,
    /// for the session to commit itself.
    NotCommitted { reason: String, paths: Vec<String> },
    /// No commit was published. The shared index and the verb's files are left alone, and flush
    /// records stay available to retry. The dispatcher exits non-zero.
    Failed { reason: String, paths: Vec<String> },
    /// The commit was published and a later check or notification failed. The dispatcher must
    /// report the published commit so the caller does not repeat the write.
    /// `HEAD` holds the paths that survive in it; for those the shared index was brought in line
    /// (or the command that does it was printed); the working tree is as the verb left it. The
    /// dispatcher exits non-zero.
    CommitStands { reason: String, paths: Vec<String> },
}

/// `git` run in the repository at `root`. `set` and `unset` adjust the child's environment; the
/// production value has neither, the tests use them to keep a machine's own git configuration out.
pub(super) struct Git<'a> {
    root: &'a Path,
    set: Vec<(OsString, OsString)>,
    unset: Vec<OsString>,
    /// Called with the first argument before each run. `None` in production; a test uses it to
    /// make something happen at an exact point of the sequence (a peer committing, a lock going).
    before: Option<&'a dyn Fn(&str)>,
}

impl<'a> Git<'a> {
    /// The production value: `git` in `root` with the environment of this process.
    pub(super) fn new(root: &'a Path) -> Git<'a> {
        Git {
            root,
            set: Vec::new(),
            unset: Vec::new(),
            before: None,
        }
    }

    /// The same `git` with `hook` called with the first argument before each run.
    #[cfg(test)]
    pub(super) fn with_before(self, hook: &'a dyn Fn(&str)) -> Git<'a> {
        Git {
            before: Some(hook),
            ..self
        }
    }
}

impl Git<'_> {
    /// Run `git -C <root> <args>`; `index` becomes `GIT_INDEX_FILE`. An error is a failure to start.
    pub(super) fn run(&self, args: &[&str], index: Option<&Path>) -> Result<Output> {
        self.command(args, index).output().context("cannot run git")
    }

    /// [`Git::run`] with `input` on the child's standard input, written from a thread of its own
    /// so a child that writes before it has read everything cannot block the run.
    pub(super) fn run_input(
        &self,
        args: &[&str],
        index: Option<&Path>,
        input: &[u8],
    ) -> Result<Output> {
        use std::io::Write;
        use std::process::Stdio;
        let mut child = self
            .command(args, index)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("cannot run git")?;
        let mut stdin = child.stdin.take().context("cannot open the stdin of git")?;
        std::thread::scope(|s| {
            // A child that exits without reading closes the pipe; `wait_with_output` reports it.
            s.spawn(move || {
                let _ = stdin.write_all(input);
            });
            child.wait_with_output().context("cannot run git")
        })
    }

    /// The `git -C <root> <args>` command with the environment of this value; calls `before`.
    fn command(&self, args: &[&str], index: Option<&Path>) -> Command {
        if let (Some(hook), Some(first)) = (self.before, args.first()) {
            hook(first);
        }
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(self.root).args(args);
        // A hook exports `GIT_INDEX_FILE` and a submodule command `GIT_DIR`: with one of them set
        // `git -C <root>` acts on another index or repository than the box's. Removed first, so a
        // test's `set` and the `index` of a step still apply.
        for var in GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        for (k, v) in &self.set {
            cmd.env(k, v);
        }
        for k in &self.unset {
            cmd.env_remove(k);
        }
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        cmd
    }

    pub(super) fn succeeds(&self, args: &[&str], index: Option<&Path>) -> Result<bool> {
        Ok(self.run(args, index)?.status.success())
    }

    /// The folder of this value below the top of the repository, with a final `/`; empty at the
    /// top. git prints the paths of `log`, `diff` and `status` from the top.
    pub(super) fn prefix(&self) -> Result<String> {
        let out = self.run(&["rev-parse", "--show-prefix"], None)?;
        anyhow::ensure!(
            out.status.success(),
            "git rev-parse --show-prefix failed: {}",
            said(&out)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        Ok(text.strip_suffix('\n').unwrap_or(&text).to_string())
    }
}

/// What `git` said, stdout then stderr, trimmed: the hook's output is in there.
fn said(out: &Output) -> String {
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    text.trim().to_string()
}
/// Why the veto of [`box_commit_vetoed`] stops a commit.
pub(super) const VETO_REASON: &str = "git config codescout.boxCommit forbids it in this checkout";

/// Whether `git config codescout.boxCommit` is `false`, `no`, `off` or `0`: the checkout forbids
/// every box commit, and a batched box records nothing either.
pub(super) fn box_commit_vetoed(git: &Git) -> Result<bool> {
    let veto = git.run(&["config", "--get", "codescout.boxCommit"], None)?;
    let value = String::from_utf8_lossy(&veto.stdout).trim().to_lowercase();
    Ok(matches!(value.as_str(), "false" | "no" | "off" | "0"))
}

/// Why `path` cannot be committed as a new entry of the box folder `dir`, or `None`.
pub(super) fn refusal(
    root: &Path,
    dir: &str,
    path: &str,
    before: &BTreeSet<String>,
) -> Option<String> {
    let clean = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    if !clean {
        return Some(format!("{path} is not a clean repo-relative path"));
    }
    if path
        .split('/')
        .any(|part| part.eq_ignore_ascii_case(".git"))
    {
        return Some(format!("{path} has a .git component"));
    }
    if !path.starts_with(&format!("{dir}/")) {
        return Some(format!("{path} is outside the box folder {dir}"));
    }
    if before.contains(path) {
        return Some(format!("{path} existed before the verb ran"));
    }
    // Every component is looked at without following links: a folder that is a link would let the
    // path leave the box, and git's own refusal of it is not something to lean on.
    let parts: Vec<&str> = path.split('/').collect();
    for (i, _) in parts.iter().enumerate() {
        let prefix = parts[..=i].join("/");
        let last = i + 1 == parts.len();
        match std::fs::symlink_metadata(root.join(&prefix)) {
            Err(_) => return Some(format!("{path} does not exist")),
            Ok(meta) if meta.file_type().is_symlink() => {
                return Some(format!("{prefix} is a symbolic link (in {path})"))
            }
            Ok(meta) if last && !meta.is_file() => {
                return Some(format!("{path} is not a regular file"))
            }
            Ok(_) => {}
        }
    }
    None
}

/// The trailer that names a commit as this run's: its value is random per run.
const NONCE_KEY: &str = "Codescout-Box-Run";

/// The commit message: the subject, then one line per entry key (the file stem), then the nonce
/// trailer after a blank line. The files attached to an entry (below `files/`) are counted after
/// the entries (`+ 1 file`), and named by no key line.
fn message(key: &str, verb: &str, paths: &[String], nonce: &str) -> String {
    let (files, entries): (Vec<&String>, Vec<&String>) = paths
        .iter()
        .partition(|p| crate::librarian::lifecycle::layout::is_box_support_path(p));
    let n = entries.len();
    let noun = if n == 1 { "entry" } else { "entries" };
    let more = match files.len() {
        0 => String::new(),
        1 => " + 1 file".to_string(),
        m => format!(" + {m} files"),
    };
    let keys: Vec<&str> = entries
        .iter()
        .map(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            name.strip_suffix(".md").unwrap_or(name)
        })
        .collect();
    format!(
        "docs(trackers): {key}: {verb} filed {n} {noun}{more}\n\n{}\n\n{NONCE_KEY}: {nonce}\n",
        keys.join("\n")
    )
}

/// Why a commit is refused when `HEAD` does not resolve.
const NO_HEAD: &str = "HEAD does not resolve: no commit yet, or not a git repository";

/// The commit `HEAD` names, or `None` when it does not resolve. An error is a failure to start
/// `git`. A commit is built on this value, read once; nothing below reads `HEAD` for a base again:
/// a peer's commit during the run must not be mistaken for the base.
fn resolve_head(git: &Git) -> Result<Option<String>> {
    let head = git.run(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], None)?;
    Ok(head
        .status
        .success()
        .then(|| String::from_utf8_lossy(&head.stdout).trim().to_string()))
}

/// The reason when `HEAD` moves away from the base before publication.
fn moved_before_commit(base: &str) -> String {
    format!("{HEAD_MOVED} during the commit (it was {base}); nothing was committed")
}

/// The start of every reason that says `HEAD` moved and nothing was committed: the check against
/// the judged base in `commit_blobs`, the pre-check, and the guarded ref update. The outcome kinds differ (`NotCommitted`, `Failed`); the one
/// marker is read by `head_moved`. It is valid on the reasons of those two outcomes only: the
/// reason of a `CommitStands` (a commit exists) never starts with it.
pub(super) const HEAD_MOVED: &str = "HEAD moved";

/// Whether `reason` says `HEAD` moved and nothing was committed ([`HEAD_MOVED`]).
pub(super) fn head_moved(reason: &str) -> bool {
    reason.starts_with(HEAD_MOVED)
}

/// The reason when `HEAD` is `head` and the caller judged against `base`.
fn not_the_judged_base(base: &str, head: &str) -> String {
    format!(
        "{HEAD_MOVED} after the chains were judged (judged against {base}, HEAD is {head}); \
         nothing is committed and the records stay; run the flush again"
    )
}

/// The result of publishing a commit from the private index.
enum Landed {
    /// Our commit sits directly on `base`.
    OnBase { sha: String },
    /// Git did not publish the prepared commit.
    Refused { reason: String },
    /// A warning after publication.
    Stands { reason: String },
}

/// Git prints paths and identities using the host's byte encoding.
fn git_os_str(bytes: &[u8]) -> Result<&std::ffi::OsStr> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(std::ffi::OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    {
        Ok(std::ffi::OsStr::new(std::str::from_utf8(bytes)?))
    }
}

/// Publish an immutable commit prepared from a private index and message. Hooks run in the
/// caller's checkout, so they see its ordinary configuration and Git state.
fn commit_index(
    git: &Git,
    index: &Path,
    base: &str,
    tree: &str,
    message: &str,
    nonce: &str,
) -> Result<Landed> {
    let refused = |reason| Ok(Landed::Refused { reason });
    let failed_step = |step, out: &Output| refused(format!("{step}: {}", said(out)));

    // A box commit must not consume or advance another operation's sequencer state.
    let git_dir = git.run(&["rev-parse", "--absolute-git-dir"], None)?;
    if !git_dir.status.success() {
        return failed_step("cannot resolve the checkout's Git directory", &git_dir);
    }
    let path = git_dir
        .stdout
        .strip_suffix(b"\n")
        .unwrap_or(&git_dir.stdout);
    #[cfg(windows)]
    let path = path.strip_suffix(b"\r").unwrap_or(path);
    let git_dir = Path::new(git_os_str(path)?);
    for name in [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ] {
        if git_dir.join(name).try_exists()? {
            return refused(format!(
                "git commit refused: a Git operation is in progress ({name})"
            ));
        }
    }
    if resolve_head(git)?.as_deref() != Some(base) {
        return refused(moved_before_commit(base));
    }

    // Git's porcelain exports this effective author to all commit hooks.
    let author = git.run(&["var", "GIT_AUTHOR_IDENT"], None)?;
    if !author.status.success() {
        return failed_step("git cannot determine the commit author", &author);
    }
    let ident = author.stdout.trim_ascii_end();
    let email_end = ident
        .windows(2)
        .rposition(|pair| pair == b"> ")
        .context("git var returned an invalid author identity")?;
    let email_start = ident[..email_end]
        .windows(2)
        .rposition(|pair| pair == b" <")
        .context("git var returned an invalid author identity")?;
    let author_date = format!("@{}", std::str::from_utf8(&ident[email_end + 2..])?);
    let author_env = [
        ("GIT_AUTHOR_NAME", git_os_str(&ident[..email_start])?),
        (
            "GIT_AUTHOR_EMAIL",
            git_os_str(&ident[email_start + 2..email_end])?,
        ),
        ("GIT_AUTHOR_DATE", std::ffi::OsStr::new(&author_date)),
    ];

    let message_path = index.with_file_name("commit-message");
    std::fs::write(&message_path, message).context("cannot write the private commit message")?;
    let hook_command = |hook| {
        let mut cmd = git.command(&["hook", "run", "--ignore-missing", hook], Some(index));
        cmd.env("GIT_EDITOR", ":").envs(author_env);
        cmd
    };
    for hook in ["pre-commit", "prepare-commit-msg", "commit-msg"] {
        let mut cmd = hook_command(hook);
        if hook != "pre-commit" {
            cmd.arg("--").arg(&message_path);
        }
        if hook == "prepare-commit-msg" {
            cmd.arg("message");
        }
        let out = cmd
            .output()
            .with_context(|| format!("cannot run {hook} hook"))?;
        if !out.status.success() {
            return refused(format!("git commit refused: {hook} hook\n{}", said(&out)));
        }
    }

    let staged = git.run(&["write-tree"], Some(index))?;
    if !staged.status.success() {
        return failed_step("git write-tree failed after the commit hooks", &staged);
    }
    if staged.stdout.trim_ascii() != tree.as_bytes() {
        return refused("git commit refused: a commit hook changed the prepared tree".into());
    }

    let message = std::fs::read(&message_path).context("cannot read the private commit message")?;
    let cleanup = git.run(&["config", "--get", "commit.cleanup"], None)?;
    if !cleanup.status.success() && cleanup.status.code() != Some(1) {
        return failed_step("cannot read commit.cleanup", &cleanup);
    }
    let message = match cleanup.stdout.trim_ascii() {
        b"verbatim" => message,
        mode @ (b"" | b"default" | b"whitespace" | b"strip" | b"scissors") => {
            let args: &[&str] = if mode == b"strip" {
                &["stripspace", "--strip-comments"]
            } else {
                &["stripspace"]
            };
            let cleaned = git.run_input(args, None, &message)?;
            if !cleaned.status.success() {
                return failed_step("git stripspace failed", &cleaned);
            }
            cleaned.stdout
        }
        other => {
            return refused(format!(
                "invalid commit.cleanup: {}",
                String::from_utf8_lossy(other)
            ))
        }
    };
    if message.is_empty() {
        return refused("git commit refused: empty commit message".into());
    }
    std::fs::write(&message_path, &message).context("cannot write the cleaned commit message")?;

    let sign = git.run(&["config", "--type=bool", "--get", "commit.gpgsign"], None)?;
    if !sign.status.success() && sign.status.code() != Some(1) {
        return failed_step("cannot read commit.gpgsign", &sign);
    }
    let mut commit = git.command(&["commit-tree", tree, "-p", base, "-F"], Some(index));
    commit.arg(&message_path).envs(author_env);
    if sign.stdout.trim_ascii() == b"true" {
        commit.arg("-S");
    }
    let out = commit.output().context("cannot run git commit-tree")?;
    if !out.status.success() {
        return failed_step("git commit-tree refused", &out);
    }
    let sha = std::str::from_utf8(&out.stdout)?.trim();

    let subject = message
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    let reflog = format!("commit: {}", String::from_utf8_lossy(subject));
    let published = git
        .command(
            &["update-ref", "-m", &reflog, "HEAD", sha, base],
            Some(index),
        )
        .envs(author_env)
        .output()
        .context("cannot run git update-ref")?;
    if !published.status.success() {
        if matches!(resolve_head(git), Ok(Some(head)) if head != base) {
            return refused(moved_before_commit(base));
        }
        return failed_step("git update-ref refused", &published);
    }

    // Post-commit hooks are notifications and cannot veto a commit which already exists.
    #[cfg(test)]
    if let Some(before) = git.before {
        before("published");
    }
    if let Err(e) = hook_command("post-commit").output() {
        return Ok(Landed::Stands {
            reason: format!("git committed {sha}, but the post-commit hook could not run: {e}"),
        });
    }
    let trailer = format!("{NONCE_KEY}: {nonce}");
    if !message
        .split(|byte| *byte == b'\n')
        .any(|line| line.trim_ascii_end() == trailer.as_bytes())
    {
        return Ok(Landed::Stands {
            reason: format!("git committed {sha}, but a hook removed the box run trailer"),
        });
    }
    Ok(Landed::OnBase {
        sha: sha.to_string(),
    })
}

/// The files `run` created, each once, in order.
pub(super) fn created_paths(run: &VerbRun) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for p in &run.created {
        if !paths.contains(p) {
            paths.push(p.clone());
        }
    }
    paths
}

/// The files `run` created that a commit or a record may take as new entries of the box folder
/// `dir`: every one of [`created_paths`], or, when there is none or one fails [`refusal`], the
/// reason and those paths. The one rule that the commit step and a batched box's records share.
pub(super) fn new_entry_paths(
    root: &Path,
    dir: &str,
    run: &VerbRun,
) -> Result<Vec<String>, (String, Vec<String>)> {
    let paths = created_paths(run);
    if paths.is_empty() {
        return Err(("the verb created no file".into(), paths));
    }
    if let Some(why) = paths
        .iter()
        .find_map(|p| refusal(root, dir, p, &run.before))
    {
        return Err((why, paths));
    }
    Ok(paths)
}

/// Commit the files `run` created, when every condition of spec § 6 holds. `dir` is the box folder
/// (repo-relative); `guard` refuses on a spent branch. See the module doc.
pub(super) fn commit_new_entries(
    root: &Path,
    guard: &BranchGuard,
    dir: &str,
    schema: &CollectionSchema,
    key: &str,
    verb: &str,
    run: &VerbRun,
) -> Result<CommitOutcome> {
    commit_with(&Git::new(root), guard, dir, schema, key, verb, run)
}

fn commit_with(
    git: &Git,
    guard: &BranchGuard,
    dir: &str,
    schema: &CollectionSchema,
    key: &str,
    verb: &str,
    run: &VerbRun,
) -> Result<CommitOutcome> {
    let paths = created_paths(run);
    let no = |reason: String, paths: &[String]| {
        Ok(CommitOutcome::NotCommitted {
            reason,
            paths: paths.to_vec(),
        })
    };

    match schema.commit {
        CommitMode::NewEntries => {}
        CommitMode::Batched => {
            return no(
                "the box's readme says commit: batched; codescout box flush commits it".into(),
                &paths,
            );
        }
        CommitMode::Never => {
            return no(
                "the box's readme does not say commit: new-entries".into(),
                &paths,
            );
        }
    }
    if box_commit_vetoed(git)? {
        return no(VETO_REASON.into(), &paths);
    }
    // Empty, or refused by `refusal`: nothing is committed, and the reason names every path.
    if let Err((why, _)) = new_entry_paths(git.root, dir, run) {
        return no(why, &paths);
    }
    guard.wrote(&paths);
    if let Some(reason) = guard.refusal() {
        // The reason names the paths, with what takes them to the target.
        let paths = Vec::new();
        return Ok(CommitOutcome::Failed { reason, paths });
    }
    // The commit this one is built on. Everything below reads it, never `HEAD` again: a peer's
    // commit during this function must not be mistaken for the base.
    let Some(base) = resolve_head(git)? else {
        return no(NO_HEAD.into(), &paths);
    };
    for p in &paths {
        if git.succeeds(&["cat-file", "-e", &format!("{base}:./{p}")], None)? {
            return no(format!("{p} is already in HEAD"), &paths);
        }
    }
    // An entry never lands before the readmes that define its collection and its box.
    let missing = uncommitted_readmes(git, dir, Some(&base))?;
    if !missing.is_empty() {
        // One line commits the readme(s) with the entries they block: an agent that wrote the
        // readme by hand has no commit line of `codescout box new` to run.
        let entry_paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        return no(
            uncommitted_readme_refusal(git.root, &missing, &entry_paths),
            &paths,
        );
    }

    // The private index lives in a folder of its own outside the repository, so git creates it.
    let scratch = tempfile::tempdir().context("cannot create the private index folder")?;
    let index = scratch.path().join("index");
    let step = |args: &[&str]| -> Result<Output> { git.run(args, Some(&index)) };

    let read = step(&["read-tree", &base])?;
    if !read.status.success() {
        return no(
            format!("git read-tree {base} failed: {}", said(&read)),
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
    let written = step(&["write-tree"])?;
    if !written.status.success() {
        return no(
            format!(
                "git write-tree in the private index failed: {}",
                said(&written)
            ),
            &paths,
        );
    }
    let failed = |reason: String| {
        Ok(CommitOutcome::Failed {
            reason,
            paths: paths.clone(),
        })
    };
    // Our commit exists in the history: the shared index is brought in line for the paths `HEAD`
    // holds before the outcome is returned, so a peer's next plain `git commit` cannot record the
    // entries as deleted. A path a peer's commit removed from `HEAD` is neither staged nor listed.
    let stands = |reason: String| {
        let held = held_in_head(git, &paths);
        sync_shared_index(git, &held, None);
        Ok(CommitOutcome::CommitStands {
            reason,
            paths: held,
        })
    };

    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let msg = message(key, verb, &paths, &nonce);
    let written = std::str::from_utf8(&written.stdout)?.trim();
    let sha = match commit_index(git, &index, &base, written, &msg, &nonce)? {
        Landed::OnBase { sha } => sha,
        Landed::Refused { reason } => return failed(reason),
        Landed::Stands { reason } => return stands(reason),
    };

    // The commit stands. The shared index gets the same entries so `git status` shows them clean:
    // only the paths `HEAD` holds, a peer's commit may have removed one since. When it fails the
    // warning is printed and the commit is not undone.
    let held = held_in_head(git, &paths);
    sync_shared_index(git, &held, Some(&sha));
    Ok(CommitOutcome::Committed { sha, paths })
}

/// What git must hold and does not before an entry of the collection folder `dir` is safe in it: the
/// readmes ([`uncommitted_readmes`]), then each path in `files` (an entry and any split children
/// already filed there). Empty where [`box_commit_vetoed`] forbids every box commit.
pub(super) fn missing_from_head(root: &Path, dir: &str, files: &[&str]) -> Result<Vec<String>> {
    let git = Git::new(root);
    if box_commit_vetoed(&git)? {
        return Ok(Vec::new());
    }
    let base = resolve_head(&git)?;
    let mut missing = uncommitted_readmes(&git, dir, base.as_deref())?;
    for file in files {
        if !holds(&git, base.as_deref(), file)? {
            missing.push((*file).to_string());
        }
    }
    Ok(missing)
}

/// Whether the commit `base` holds `path`; no commit holds nothing.
fn holds(git: &Git, base: Option<&str>, path: &str) -> Result<bool> {
    match base {
        Some(base) => git.succeeds(&["cat-file", "-e", &format!("{base}:./{path}")], None),
        None => Ok(false),
    }
}

/// Whether the commit `base` holds any case-variant of `readme.md` directly inside `folder`; no
/// commit holds nothing.
pub(super) fn holds_readme(git: &Git, base: Option<&str>, folder: &str) -> Result<bool> {
    let Some(base) = base else {
        return Ok(false);
    };
    if holds(git, Some(base), &format!("{folder}/readme.md"))? {
        return Ok(true);
    }
    let tree_spec = format!("{base}:./{folder}");
    let kind = git.run(&["cat-file", "-t", &tree_spec], None)?;
    if !kind.status.success() || kind.stdout.trim_ascii() != b"tree" {
        return Ok(false);
    }
    let out = git.run(&["ls-tree", "--full-tree", "-z", &tree_spec], None)?;
    anyhow::ensure!(
        out.status.success(),
        "git ls-tree {tree_spec} failed: {}",
        said(&out)
    );
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter(|entry| !entry.is_empty())
        .any(|entry| {
            let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
                return false;
            };
            let meta = &entry[..tab];
            let name = String::from_utf8_lossy(&entry[tab + 1..]);
            meta.windows(6).any(|w| w == b" blob ") && name.eq_ignore_ascii_case("readme.md")
        }))
}

/// The repo-relative path of the readme file in `folder` on disk (matching `readme.md`
/// case-insensitively), or `None` when `folder` holds no such regular file.
pub(super) fn disk_readme(root: &Path, folder: &str) -> Option<String> {
    let entries = std::fs::read_dir(root.join(folder)).ok()?;
    let mut matches: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            (name.eq_ignore_ascii_case("readme.md") && e.path().is_file())
                .then(|| format!("{folder}/{name}"))
        })
        .collect();
    matches.sort();
    matches
        .iter()
        .find(|p| p.ends_with("/readme.md"))
        .cloned()
        .or_else(|| matches.into_iter().next())
}

/// The refusal line when `missing` (one or more collection/box readmes) are not in `HEAD` yet:
/// names one command that commits every missing readme together with the `paths` they block. The
/// paths are relative to `root`, so away from it the command carries `git -C <root>`
/// ([`commit_line_here`](super::record::commit_line_here)).
pub(super) fn uncommitted_readme_refusal(
    root: &Path,
    missing: &[String],
    paths: &[&str],
) -> String {
    let files = missing
        .iter()
        .map(String::as_str)
        .chain(paths.iter().copied())
        .map(super::promote::quoted)
        .collect::<Vec<_>>()
        .join(" ");
    let first = missing.first().map(String::as_str).unwrap_or_default();
    let message = super::promote::quoted(&format!("docs: {first}"));
    let command = super::record::commit_line_here(
        &format!("git add -- {files} && git commit -m {message} -- {files}"),
        root,
    );
    match missing {
        [one] => format!("{one} is not committed; commit it first, with its entries: {command}"),
        many => format!(
            "{} are not committed; commit them first, with their entries: {command}",
            many.join(", ")
        ),
    }
}

/// The readmes of the collection folder `dir` and of its box that `base` lacks: the box readme
/// (`dir`'s parent) when a readme exists there in the working tree; the collection readme always.
/// Recognizes any case variant of `readme.md` in `base` and on disk.
pub(super) fn uncommitted_readmes(git: &Git, dir: &str, base: Option<&str>) -> Result<Vec<String>> {
    let mut missing = Vec::new();
    if let Some(parent) = Path::new(dir)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        let parent = parent.to_string_lossy();
        if let Some(box_readme) = disk_readme(git.root, &parent) {
            if !holds_readme(git, base, &parent)? {
                missing.push(box_readme);
            }
        }
    }
    if !holds_readme(git, base, dir)? {
        let collection = disk_readme(git.root, dir).unwrap_or_else(|| format!("{dir}/readme.md"));
        missing.push(collection);
    }
    Ok(missing)
}

/// One path of a batched commit and the blob it takes in the commit, by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedBlob {
    /// Relative to the folder `git` runs in.
    pub path: String,
    /// `Blob::Absent` removes the path.
    pub blob: Blob,
}

/// Commit `staged` in one commit, built from a private index that holds `HEAD` plus those paths at
/// their recorded blobs. The blob is staged by id, never the file on disk, so a writer that skips
/// the lock cannot slip bytes in between the check and the commit; a path whose blob is
/// `Blob::Absent` is removed. Both commit modes publish only if `HEAD` still names the base.
///
/// `base` is the commit the caller judged the paths against. When `HEAD` is not `base`, nothing is
/// committed: the outcome is `NotCommitted` with a reason for which [`head_moved`] holds.
///
/// The message is `subject`, `body`, then the trailers: `Co-Authored-Session-Id` once for each
/// distinct non-empty entry of `co_authors`, and the box run trailer. The
/// `Session-Id` trailer is added by the repository's own hooks.
///
/// Paths are relative to the folder `git` runs in. The shared index is brought in line, by blob id
/// and never from the working file, for each path the history still holds as recorded.
pub(super) fn commit_blobs(
    git: &Git,
    base: &str,
    staged: &[StagedBlob],
    subject: &str,
    body: &str,
    co_authors: &[String],
) -> Result<CommitOutcome> {
    let mut wanted: Vec<StagedBlob> = Vec::new();
    for s in staged {
        match wanted.iter_mut().find(|w| w.path == s.path) {
            Some(w) => w.blob = s.blob.clone(),
            None => wanted.push(s.clone()),
        }
    }
    let paths: Vec<String> = wanted.iter().map(|s| s.path.clone()).collect();
    let no = |reason: String| {
        Ok(CommitOutcome::NotCommitted {
            reason,
            paths: paths.clone(),
        })
    };
    if wanted.is_empty() {
        return no("no path to commit".into());
    }
    let mut who: Vec<&str> = Vec::new();
    for c in co_authors
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
    {
        if c.chars().any(char::is_control) {
            return no(format!("the co-author id {c:?} is not one line of text"));
        }
        if !who.contains(&c) {
            who.push(c);
        }
    }
    let Some(head) = resolve_head(git)? else {
        return no(NO_HEAD.into());
    };
    // The caller judged the paths against `base`; a commit on any other `HEAD` would carry them
    // onto a version nobody checked.
    if head != base {
        return no(not_the_judged_base(base, &head));
    }
    let base = head;
    // `--cacheinfo` names a path from the top of the work tree, the other commands from the folder
    // `git` runs in.
    let prefix = git.run(&["rev-parse", "--show-prefix"], None)?;
    if !prefix.status.success() {
        return no(format!(
            "git rev-parse --show-prefix failed: {}",
            said(&prefix)
        ));
    }
    let prefix = String::from_utf8_lossy(&prefix.stdout).trim().to_string();

    let scratch = tempfile::tempdir().context("cannot create the private index folder")?;
    let index = scratch.path().join("index");
    let step = |args: &[&str]| -> Result<Output> { git.run(args, Some(&index)) };
    let read = step(&["read-tree", &base])?;
    if !read.status.success() {
        return no(format!("git read-tree {base} failed: {}", said(&read)));
    }

    // Each id is resolved to the full id of a blob first: the history is compared by full id
    // below, and an id the object store lacks is named here, before anything is staged. A path
    // that already holds its recorded blob in the base changes nothing and is left out.
    let mut entries: Vec<(String, Option<String>)> = Vec::new();
    for s in &wanted {
        let full = match &s.blob {
            Blob::Absent => None,
            Blob::Id(id) => {
                let spec = format!("{id}^{{blob}}");
                let out = git.run(&["rev-parse", "--verify", &spec], None)?;
                if !out.status.success() {
                    return Ok(CommitOutcome::Failed {
                        reason: format!(
                            "{id} is not a blob in the object store (for {}): {}",
                            s.path,
                            said(&out)
                        ),
                        paths: paths.clone(),
                    });
                }
                Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
            }
        };
        if !holds_blob(git, &base, &s.path, full.as_deref())? {
            entries.push((s.path.clone(), full));
        }
    }
    if entries.is_empty() {
        return no("nothing to commit: every staged path already matches HEAD".into());
    }
    let plan = IndexPlan { entries, prefix };
    let paths = plan.paths();
    let failed = |reason: String| {
        Ok(CommitOutcome::Failed {
            reason,
            paths: paths.clone(),
        })
    };
    for args in plan.commands() {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = step(&args)?;
        if !out.status.success() {
            return failed(format!(
                "git update-index in the private index failed: {}",
                said(&out)
            ));
        }
    }
    let written = step(&["write-tree"])?;
    if !written.status.success() {
        return failed(format!(
            "git write-tree in the private index failed: {}",
            said(&written)
        ));
    }
    // Our commit exists in the history: the shared index is brought in line for the paths the
    // history still holds as recorded, so a peer's next plain `git commit` cannot undo the commit.
    let stands = |reason: String| {
        let kept = plan.still_in_head(git);
        sync_shared_index_blobs(git, &kept, None);
        Ok(CommitOutcome::CommitStands {
            reason,
            paths: kept.paths(),
        })
    };

    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let msg = batch_message(subject, body, &who, &nonce);
    let written = std::str::from_utf8(&written.stdout)?.trim();
    let sha = match commit_index(git, &index, &base, written, &msg, &nonce)? {
        Landed::OnBase { sha } => sha,
        Landed::Refused { reason } => return failed(reason),
        Landed::Stands { reason } => return stands(reason),
    };
    let kept = plan.still_in_head(git);
    sync_shared_index_blobs(git, &kept, Some(&sha));
    Ok(CommitOutcome::Committed { sha, paths })
}

/// Whether `rev` holds `path` at the blob `id` (`None`: holds no such path). An error is a failure
/// to start `git`.
fn holds_blob(git: &Git, rev: &str, path: &str, id: Option<&str>) -> Result<bool> {
    let spec = format!("{rev}:./{path}");
    let out = git.run(&["rev-parse", "--verify", "--quiet", &spec], None)?;
    Ok(if out.status.success() {
        id == Some(String::from_utf8_lossy(&out.stdout).trim())
    } else {
        id.is_none()
    })
}

/// The message of a batched commit: the subject, the body, then the trailers.
fn batch_message(subject: &str, body: &str, co_authors: &[&str], nonce: &str) -> String {
    let mut msg = subject.trim_end().to_string();
    if !body.trim().is_empty() {
        msg.push_str("\n\n");
        msg.push_str(body.trim_end());
    }
    msg.push('\n');
    for c in co_authors {
        msg.push_str(&format!("\n{CO_AUTHOR_KEY}: {c}"));
    }
    msg.push_str(&format!("\n{NONCE_KEY}: {nonce}\n"));
    msg
}

/// The trailer that names a session whose writes a batched commit carries.
const CO_AUTHOR_KEY: &str = "Co-Authored-Session-Id";

/// The paths of a batched commit with the full blob id each takes (`None`: removed), and the
/// `update-index` commands that stage them. The same commands bring the shared index in line.
struct IndexPlan {
    /// Path from the folder `git` runs in, and the full blob id.
    entries: Vec<(String, Option<String>)>,
    /// The folder `git` runs in, from the top of the work tree: `""` or `"sub/dir/"`.
    prefix: String,
}

impl IndexPlan {
    /// Removals first, so a path that turns from a file into a folder is freed before the add.
    /// `--force-remove` drops the entry whether or not the file exists: a file that is back on
    /// disk is not staged.
    fn commands(&self) -> Vec<Vec<String>> {
        let mut out = Vec::new();
        let removed: Vec<&str> = self
            .entries
            .iter()
            .filter(|(_, id)| id.is_none())
            .map(|(p, _)| p.as_str())
            .collect();
        if !removed.is_empty() {
            let mut cmd = vec![
                "update-index".to_string(),
                "--force-remove".into(),
                "--".into(),
            ];
            cmd.extend(removed.iter().map(|p| p.to_string()));
            out.push(cmd);
        }
        let mut add = vec!["update-index".to_string(), "--add".into()];
        for (p, id) in &self.entries {
            if let Some(id) = id {
                add.push("--cacheinfo".into());
                add.push(format!("100644,{id},{}{p}", self.prefix));
            }
        }
        if add.len() > 2 {
            out.push(add);
        }
        out
    }

    /// The entries the history still holds as recorded: a written path at its blob, a removed
    /// path absent. One a later peer commit changed or re-added is that commit's, and its index
    /// entry is left alone. A `git` that cannot answer keeps the entry: the printed command is then
    /// the repair.
    fn still_in_head(&self, git: &Git) -> IndexPlan {
        let entries = self
            .entries
            .iter()
            .filter(|(p, id)| holds_blob(git, "HEAD", p, id.as_deref()).unwrap_or(true))
            .cloned()
            .collect();
        IndexPlan {
            entries,
            prefix: self.prefix.clone(),
        }
    }

    fn paths(&self) -> Vec<String> {
        self.entries.iter().map(|(p, _)| p.clone()).collect()
    }
}

/// The `git` commands of `plan` in the shared index, so `git status` shows the committed paths
/// clean and a peer's plain `git commit` cannot put a removed entry back. Peers hold its lock
/// briefly and often, so each command gets the tries `sync_shared_index` gets. When one still
/// fails the commit is not undone: the commands that finish the job are printed.
fn sync_shared_index_blobs(git: &Git, plan: &IndexPlan, sha: Option<&str>) -> bool {
    let mut failures: Vec<(String, String)> = Vec::new();
    for args in plan.commands() {
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Err(why) = run_in_shared_index(git, &words) {
            let line: Vec<String> = std::iter::once("git".to_string())
                .chain(args.iter().map(|a| quote_path(a)))
                .collect();
            failures.push((why, line.join(" ")));
        }
    }
    if failures.is_empty() {
        return true;
    }
    let whys: Vec<&str> = failures.iter().map(|(w, _)| w.as_str()).collect();
    let cmds: Vec<&str> = failures.iter().map(|(_, c)| c.as_str()).collect();
    eprintln!(
        "warning: committed {}, but the shared index could not be updated ({}); until then git \
         shows the committed paths as staged changes. Run: {}",
        sha.unwrap_or("(see git log)"),
        whys.join("; "),
        cmds.join(" && ")
    );
    false
}

/// `update-index --add` of `paths` in the shared index, so `git status` shows them clean. Peers hold
/// its lock briefly and often, so a few tries. The caller passes only paths `HEAD` holds: adding a
/// path that is not in `HEAD` would stage a file nobody committed.
/// When it still fails the commit is not undone: the command that finishes the job is printed.
/// Returns whether the shared index is in line.
fn sync_shared_index(git: &Git, paths: &[String], sha: Option<&str>) -> bool {
    if paths.is_empty() {
        return true;
    }
    let mut add = vec!["update-index", "--add", "--"];
    add.extend(paths.iter().map(String::as_str));
    match run_in_shared_index(git, &add) {
        Ok(()) => true,
        Err(why) => {
            eprintln!(
                "{}",
                finish_by_hand(sha.unwrap_or("(see git log)"), &why, paths)
            );
            false
        }
    }
}

/// Run `args` in the shared index, with a few tries while a peer holds its lock. `Err` is the last
/// thing `git` said, or why it could not start (that one is not retried).
fn run_in_shared_index(git: &Git, args: &[&str]) -> std::result::Result<(), String> {
    let mut why = String::new();
    for attempt in 0..SHARED_INDEX_TRIES {
        if attempt > 0 {
            std::thread::sleep(SHARED_INDEX_PAUSE);
        }
        match git.run(args, None) {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => why = said(&out),
            Err(e) => return Err(format!("{e:#}")),
        }
    }
    Err(why)
}

/// The paths `HEAD` holds. A `git` that cannot answer keeps the path: the printed command is then
/// the repair.
fn held_in_head(git: &Git, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|p| {
            git.succeeds(&["cat-file", "-e", &format!("HEAD:./{p}")], None)
                .unwrap_or(true)
        })
        .cloned()
        .collect()
}

/// `p` as one word of a POSIX shell command line.
fn quote_path(p: &str) -> String {
    format!("'{}'", p.replace('\'', "'\\''"))
}

const SHARED_INDEX_TRIES: u32 = 5;
const SHARED_INDEX_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

/// The warning when the commit stands but the shared index could not be updated.
fn finish_by_hand(sha: &str, why: &str, paths: &[String]) -> String {
    let quoted: Vec<String> = paths.iter().map(|p| quote_path(p)).collect();
    format!(
        "warning: committed {sha}, but the shared index could not be updated ({why}); until \
         then git shows the entries as a staged deletion plus an untracked file. Run: \
         git update-index --add -- {}",
        quoted.join(" ")
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    const DIR: &str = "docs/boxes/l/l";

    /// The process environment is not touched: a test that sets `GIT_INDEX_FILE` is global and racy,
    /// so the one builder is inspected, as `open::git_command` is.
    // mutation: `command` removes none of `GIT_REDIRECTING_ENV`, or removes them after it sets the
    // index of a step.
    #[test]
    fn the_git_command_removes_the_variables_that_redirect_git_and_keeps_the_index_of_a_step() {
        let git = Git::new(Path::new("."));
        let cmd = git.command(&["status"], None);
        for var in GIT_REDIRECTING_ENV {
            let entry = cmd
                .get_envs()
                .find(|(k, _)| *k == std::ffi::OsStr::new(var));
            assert_eq!(entry, Some((std::ffi::OsStr::new(var), None)), "{var}");
        }
        let index = Path::new("/an/index");
        let cmd = git.command(&["status"], Some(index));
        let entry = cmd
            .get_envs()
            .find(|(k, _)| *k == std::ffi::OsStr::new("GIT_INDEX_FILE"));
        assert_eq!(
            entry,
            Some((
                std::ffi::OsStr::new("GIT_INDEX_FILE"),
                Some(index.as_os_str())
            )),
            "the index of a step is set after the removal"
        );
    }

    fn readme(commit: bool) -> String {
        readme_line(if commit { "commit: new-entries\n" } else { "" })
    }

    /// A readme whose frontmatter ends with `line`: empty, or one `key: value` line.
    pub(in crate::cli::boxes) fn readme_line(line: &str) -> String {
        format!(
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\n{line}---\n"
        )
    }

    /// A temporary git repository with one commit, a real `git`, its own identity and hooks folder,
    /// and a scratch home so no global git configuration or ignore file reaches the child.
    pub(in crate::cli::boxes) struct T {
        pub(in crate::cli::boxes) repo: tempfile::TempDir,
        pub(in crate::cli::boxes) home: tempfile::TempDir,
    }

    impl T {
        pub(in crate::cli::boxes) fn git(&self) -> Git<'_> {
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
                    "GIT_PREFIX".into(),
                    "GIT_COMMON_DIR".into(),
                    "GIT_OBJECT_DIRECTORY".into(),
                ],
                before: None,
            }
        }

        pub(in crate::cli::boxes) fn g(&self, args: &[&str]) -> String {
            let out = self.git().run(args, None).unwrap();
            assert!(out.status.success(), "git {args:?}: {}", said(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }

        pub(in crate::cli::boxes) fn write(&self, rel: &str, text: &str) {
            let p = self.repo.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn schema(&self) -> CollectionSchema {
            let loaded = load_collection(self.repo.path(), "l").unwrap();
            loaded.tree.collections[0].schema.clone()
        }

        fn commit(&self, paths: &[&str], before: &[&str]) -> CommitOutcome {
            self.commit_by(&self.git(), paths, before).unwrap()
        }

        fn commit_by(&self, git: &Git, paths: &[&str], before: &[&str]) -> Result<CommitOutcome> {
            let run = VerbRun {
                code: 0,
                created: paths.iter().map(|p| p.to_string()).collect(),
                before: before.iter().map(|p| p.to_string()).collect(),
                stdout_tail: String::new(),
                stderr_tail: String::new(),
            };
            let guard = BranchGuard::new(self.repo.path());
            commit_with(git, &guard, DIR, &self.schema(), "l", "file", &run)
        }

        /// `HEAD` and the shared index, to compare before and after.
        fn state(&self) -> (String, String) {
            (self.g(&["rev-parse", "HEAD"]), self.g(&["ls-files", "-s"]))
        }
    }

    fn repo(commit: bool) -> T {
        repo_with_readme(&readme(commit))
    }

    pub(in crate::cli::boxes) fn repo_with_readme(readme_text: &str) -> T {
        repo_with_readme_at(tempfile::tempdir().unwrap(), readme_text)
    }

    fn repo_with_readme_at(repo: tempfile::TempDir, readme_text: &str) -> T {
        let t = T {
            repo,
            home: tempfile::tempdir().unwrap(),
        };
        t.g(&["init", "-q", "-b", "main"]);
        t.g(&["config", "user.name", "t"]);
        t.g(&["config", "user.email", "t@example.com"]);
        t.g(&["config", "commit.gpgsign", "false"]);
        let hooks = t.repo.path().join(".git/hooks");
        let configured = t
            .git()
            .command(&["config", "core.hooksPath"], None)
            .arg(hooks)
            .output()
            .unwrap();
        assert!(configured.status.success(), "{}", said(&configured));
        t.write(&format!("{DIR}/readme.md"), readme_text);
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
    /// A blob with `text` in the object store of `t`, written from outside the working tree.
    fn blob(t: &T, text: &str) -> String {
        let src = t.home.path().join("blob-source");
        std::fs::write(&src, text).unwrap();
        t.g(&["hash-object", "-w", src.to_str().unwrap()])
    }

    fn id_of(t: &T, text: &str, path: &str) -> StagedBlob {
        StagedBlob {
            path: path.to_string(),
            blob: Blob::Id(blob(t, text)),
        }
    }

    fn gone(path: &str) -> StagedBlob {
        StagedBlob {
            path: path.to_string(),
            blob: Blob::Absent,
        }
    }

    /// `commit_blobs` with the base the caller judged against: `HEAD` as it is now (empty when it
    /// does not resolve), read outside `git` so a `before` hook does not see it.
    fn commit_blobs_by(
        git: &Git,
        staged: &[StagedBlob],
        co_authors: &[&str],
    ) -> Result<CommitOutcome> {
        let base = Command::new("git")
            .arg("-C")
            .arg(git.root)
            .args(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
            .output()
            .unwrap();
        let base = String::from_utf8_lossy(&base.stdout).trim().to_string();
        commit_blobs_with_base(git, &base, staged, co_authors)
    }

    fn commit_blobs_with_base(
        git: &Git,
        base: &str,
        staged: &[StagedBlob],
        co_authors: &[&str],
    ) -> Result<CommitOutcome> {
        let co: Vec<String> = co_authors.iter().map(|c| c.to_string()).collect();
        commit_blobs(git, base, staged, "docs(box): flush l", "one\ntwo", &co)
    }

    // mutation: `commit_with` asks no guard, or asks it before it knows that the verb made a file.
    #[test]
    fn commit_with_refuses_on_a_spent_branch_and_leaves_the_file() {
        let t = repo(true);
        crate::cli::boxes::guard::tests::spend(t.repo.path());
        let before = t.state();
        let path = new_entry(&t, "a.md");
        let CommitOutcome::Failed { reason, paths } = t.commit(&[&path], &[]) else {
            panic!("the commit is refused");
        };
        assert!(reason.starts_with("work is spent: "), "{reason}");
        assert_eq!(paths, Vec::<String>::new(), "the reason names them");
        let first = reason.lines().next().unwrap();
        assert!(
            first.ends_with(&format!("left in the working tree: {path}")),
            "{reason}"
        );
        assert_eq!(t.state(), before);
        assert!(t.repo.path().join(&path).is_file());
        // A verb that made no file wrote nothing to refuse.
        not_committed(t.commit(&[], &[]));
        // On the target the same write is committed.
        t.g(&["checkout", "-q", "dev"]);
        assert!(matches!(
            t.commit(&[&path], &[]),
            CommitOutcome::Committed { .. }
        ));
    }

    #[test]
    fn commit_blobs_refuses_when_head_is_not_the_expected_base() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        let judged = t.g(&["rev-parse", "HEAD"]);
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        // A peer commits after the caller judged the paths, before the commit step reads `HEAD`.
        let inject = |first: &str| {
            if first == "rev-parse" && !peer.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_with_base(&git, &judged, &staged, &[]).unwrap();
        assert!(peer.get(), "the peer committed");
        let CommitOutcome::NotCommitted { reason, paths } = out else {
            panic!("{out:?}");
        };
        assert!(head_moved(&reason), "{reason}");
        assert!(reason.contains(&judged), "{reason}");
        assert_eq!(paths, std::slice::from_ref(&path));
        // `HEAD` is the peer's commit on the judged base, and the shared index equals it.
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "peer");
        assert_eq!(t.g(&["rev-parse", "HEAD~1"]), judged);
        assert_eq!(t.g(&["show", &format!("HEAD:{path}")]), "old");
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
        assert_eq!(t.g(&["ls-files", "--", "peer.txt"]), "peer.txt");
    }

    #[test]
    fn commit_blobs_accepts_a_message_longer_than_one_argument() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        let base = t.g(&["rev-parse", "HEAD"]);
        // 2,000 lines of 80 bytes: past the 128 KiB a single argument may hold.
        let body: String = (0..2000).map(|i| format!("{i:079}\n")).collect();
        assert!(body.len() > 128 * 1024);
        let out = commit_blobs(&t.git(), &base, &staged, "docs(box): flush l", &body, &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        let msg = t.g(&["log", "-1", "--format=%B"]);
        assert!(msg.starts_with("docs(box): flush l\n\n"), "{}", &msg[..80]);
        assert!(
            msg.contains(body.trim_end()),
            "the whole body is in the commit"
        );
    }

    #[test]
    fn commit_blobs_commits_the_recorded_blob_not_the_file_on_disk() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        let swapped = std::cell::Cell::new(false);
        // A writer that skips the lock rewrites the file before the first `update-index`.
        let inject = |first: &str| {
            if first == "update-index" && !swapped.replace(true) {
                t.write(&path, "on disk\n");
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        let CommitOutcome::Committed { sha, paths } = out else {
            panic!("{out:?}");
        };
        assert_eq!(paths, std::slice::from_ref(&path));
        assert_eq!(sha, t.g(&["rev-parse", "HEAD"]));
        assert_eq!(t.g(&["show", &format!("HEAD:{path}")]), "recorded");
        // The working file is the writer's and stays; the shared index holds the recorded blob, so
        // the file differs from the index and the index equals `HEAD`.
        assert_eq!(
            std::fs::read_to_string(t.repo.path().join(&path)).unwrap(),
            "on disk\n"
        );
        assert_eq!(t.g(&["diff", "--name-only", "--", &path]), path);
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn commit_blobs_removes_a_path_and_syncs_the_removal_into_the_shared_index() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        std::fs::remove_file(t.repo.path().join(&path)).unwrap();
        t.write("peer.txt", "peer\n");
        t.g(&["add", "peer.txt"]);
        let out = commit_blobs_by(&t.git(), &[gone(&path)], &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", &path]), "");
        assert_eq!(t.g(&["ls-files", "--", &path]), "");
        // Only the peer's staged file is left staged: the removal is not staged a second time and
        // is not put back by a plain `git commit`.
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "peer.txt");
        assert_eq!(
            t.g(&["show", "--name-status", "--format=", "HEAD"]),
            format!("D\t{path}")
        );
    }

    #[test]
    fn commit_blobs_never_stages_a_file_that_is_back_on_disk_when_it_removes_the_path() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        // The file still exists: the recorded post is `absent`, a later write is not ours.
        let out = commit_blobs_by(&t.git(), &[gone(&path)], &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", &path]), "");
        assert_eq!(t.g(&["ls-files", "--", &path]), "");
        assert_eq!(
            t.g(&["status", "--porcelain", "--", &path]),
            format!("?? {path}")
        );
    }

    #[test]
    fn commit_blobs_does_not_publish_if_head_moves() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        let inject = |first: &str| {
            if first == "update-ref" && !peer.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("HEAD moved"), "{reason}");
        assert!(reason.contains("nothing was committed"), "{reason}");
        assert_eq!(t.g(&["rev-list", "--count", "HEAD"]), "2");
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "peer");
        assert_eq!(t.g(&["show", &format!("HEAD:{path}")]), "old");
        assert_eq!(
            t.g(&["ls-tree", "--name-only", "HEAD", "peer.txt"]),
            "peer.txt"
        );
        // The shared index never saw the recorded blob.
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn commit_blobs_writes_one_co_authored_trailer_per_co_author() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        let out =
            commit_blobs_by(&t.git(), &staged, &["s1", "s2", "s1", "", "  ", " s3 "]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(
            t.g(&[
                "log",
                "-1",
                "--format=%(trailers:key=Co-Authored-Session-Id,valueonly,separator=%x2C)"
            ]),
            "s1,s2,s3"
        );
        let body = t.g(&["log", "-1", "--format=%B"]);
        let (text, trailers) = body.rsplit_once("\n\n").unwrap();
        assert_eq!(text, "docs(box): flush l\n\none\ntwo");
        let lines: Vec<&str> = trailers.lines().collect();
        assert_eq!(lines.len(), 4, "{trailers}");
        assert!(lines[3].starts_with("Codescout-Box-Run: "), "{trailers}");
    }

    #[test]
    fn commit_blobs_writes_the_nonce_trailer_without_a_co_author() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        let out = commit_blobs_by(&t.git(), &staged, &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["log", "-1", "--format=%b"]).lines().count(), 4);
        assert_eq!(
            t.g(&[
                "log",
                "-1",
                "--format=%(trailers:key=Co-Authored-Session-Id)"
            ]),
            ""
        );
    }

    #[test]
    fn commit_blobs_reports_its_own_sha_under_a_peer_commit_with_the_same_subject() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "docs(box): flush l", "--", "peer.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        let CommitOutcome::Committed { sha, .. } = out else {
            panic!("{out:?}");
        };
        assert_eq!(sha, t.g(&["rev-parse", "HEAD~1"]));
        assert_eq!(t.g(&["show", "--name-only", "--format=", &sha]), path);
    }

    #[test]
    fn commit_blobs_with_nothing_staged_commits_nothing() {
        let t = repo(true);
        let before = t.state();
        let out = commit_blobs_by(&t.git(), &[], &[]).unwrap();
        let reason = not_committed(out);
        assert!(reason.contains("no path"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn commit_blobs_is_refused_before_the_first_commit() {
        let t = T {
            repo: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
        };
        t.g(&["init", "-q", "-b", "main"]);
        let id = blob(&t, "x\n");
        let staged = [StagedBlob {
            path: "a.md".into(),
            blob: Blob::Id(id),
        }];
        let out = commit_blobs_by(&t.git(), &staged, &[]).unwrap();
        let reason = not_committed(out);
        assert!(reason.contains("HEAD does not resolve"), "{reason}");
        assert_eq!(t.g(&["ls-files"]), "");
    }

    #[test]
    fn commit_blobs_with_a_blob_missing_from_the_object_store_changes_nothing() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let other = format!("{DIR}/other.md");
        let staged = [
            id_of(&t, "recorded\n", &other),
            StagedBlob {
                path: path.clone(),
                blob: Blob::Id("0123456789012345678901234567890123456789".into()),
            },
        ];
        t.write("peer.txt", "peer\n");
        t.g(&["add", "peer.txt"]);
        let before = t.state();
        let out = commit_blobs_by(&t.git(), &staged, &[]).unwrap();
        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(
            reason.contains("0123456789012345678901234567890123456789"),
            "{reason}"
        );
        assert_eq!(t.state(), before);
        assert_eq!(t.g(&["ls-files", "--", &other]), "");
    }

    #[test]
    fn commit_blobs_in_a_subdirectory_root_names_paths_from_that_folder() {
        let t = repo(true);
        t.write("sub/a.md", "a\n");
        t.g(&["add", "sub/a.md"]);
        t.g(&["commit", "-q", "-m", "sub"]);
        let id = blob(&t, "recorded\n");
        let sub = t.repo.path().join("sub");
        let git = Git {
            root: &sub,
            ..t.git()
        };
        let staged = [
            StagedBlob {
                path: "a.md".into(),
                blob: Blob::Id(id),
            },
            StagedBlob {
                path: "new.md".into(),
                blob: Blob::Id(blob(&t, "new\n")),
            },
        ];
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["show", "HEAD:sub/a.md"]), "recorded");
        assert_eq!(t.g(&["show", "HEAD:sub/new.md"]), "new");
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", "new.md"]), "");
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
        let out = commit_blobs_by(&git, &[gone("a.md")], &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", "sub/a.md"]), "");
        assert_eq!(t.g(&["ls-files", "--", "sub/a.md"]), "");
    }
    #[test]
    fn commit_blobs_leaves_a_path_a_later_peer_commit_changed_or_re_added_alone() {
        let t = repo(true);
        let changed = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &changed), gone("other.txt")];
        let ours = blob(&t, "recorded\n");
        let peer = std::cell::Cell::new(false);
        // After our commit, before the lookup: a peer commit changes `old.md` and brings back
        // `other.txt`, which ours removed. The shared index then holds the peer's entries.
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.write(&changed, "peer version\n");
                t.write("other.txt", "back\n");
                t.g(&["add", &changed, "other.txt"]);
                t.g(&["commit", "-q", "-m", "peer"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        let CommitOutcome::Committed { sha, paths } = out else {
            panic!("{out:?}");
        };
        assert_eq!(sha, t.g(&["rev-parse", "HEAD~1"]));
        assert_eq!(paths, vec![changed.clone(), "other.txt".to_string()]);
        // Neither of our entries was written over the peer's commit.
        let theirs = t.g(&["rev-parse", &format!("HEAD:{changed}")]);
        assert_ne!(theirs, ours);
        assert!(
            t.g(&["ls-files", "-s", "--", &changed]).contains(&theirs),
            "the shared index lost the peer's blob"
        );
        assert_eq!(t.g(&["ls-files", "--", "other.txt"]), "other.txt");
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn commit_blobs_that_stands_brings_the_shared_index_in_line() {
        let t = repo(true);
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path), gone("other.txt")];
        let ours = blob(&t, "recorded\n");
        let out = commit_blobs_by(&t.git(), &staged, &[]).unwrap();
        let CommitOutcome::CommitStands { reason, paths } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("removed the box run trailer"), "{reason}");
        assert_eq!(paths, vec![path.clone(), "other.txt".to_string()]);
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "rewritten");
        assert_eq!(t.g(&["rev-list", "--count", "HEAD"]), "2");
        // The shared index matches the commit: the recorded blob, and the removal.
        assert!(t.g(&["ls-files", "-s", "--", &path]).contains(&ours));
        assert_eq!(t.g(&["ls-files", "--", "other.txt"]), "");
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn a_blobs_stand_lists_only_the_paths_the_history_still_holds_as_recorded() {
        let t = repo(true);
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path), gone("other.txt")];
        let peer = std::cell::Cell::new(false);
        // A peer commit brings `other.txt` back after ours removed it.
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.write("other.txt", "back\n");
                t.g(&["add", "other.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "other.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        let CommitOutcome::CommitStands { paths, .. } = out else {
            panic!("{out:?}");
        };
        assert_eq!(paths, std::slice::from_ref(&path));
        assert_eq!(t.g(&["ls-files", "--", "other.txt"]), "other.txt");
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
    }
    #[test]
    fn commit_blobs_does_not_stage_a_path_a_later_peer_commit_deleted() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        let peer = std::cell::Cell::new(false);
        // After our commit, before the lookup: a peer commit deletes `old.md` from the tip.
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.g(&["rm", "-q", "--cached", &path]);
                t.g(&["commit", "-q", "-m", "peer deletes"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = commit_blobs_by(&git, &staged, &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", &path]), "");
        assert_eq!(t.g(&["ls-files", "--", &path]), "");
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn commit_blobs_of_paths_that_already_match_head_is_not_a_commit() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        // `old.md` holds this blob in HEAD; `nope.md` is absent from HEAD and recorded absent.
        let staged = [id_of(&t, "old\n", &path), gone(&format!("{DIR}/nope.md"))];
        let before = t.state();
        let reason = not_committed(commit_blobs_by(&t.git(), &staged, &[]).unwrap());
        assert!(reason.contains("nothing to commit"), "{reason}");
        assert!(reason.contains("matches HEAD"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn commit_blobs_lists_only_the_paths_that_change_something() {
        let t = repo(true);
        let same = format!("{DIR}/old.md");
        let staged = [id_of(&t, "old\n", &same), id_of(&t, "two\n", "other.txt")];
        let out = commit_blobs_by(&t.git(), &staged, &[]).unwrap();
        let CommitOutcome::Committed { paths, .. } = out else {
            panic!("{out:?}");
        };
        assert_eq!(paths, vec!["other.txt".to_string()]);
        assert_eq!(
            t.g(&["show", "--name-only", "--format=", "HEAD"]),
            "other.txt"
        );
    }

    #[test]
    fn it_commits_one_new_entry_and_nothing_else() {
        let t = repo(true);
        t.write("peer.txt", "peer\n");
        t.g(&["add", "peer.txt"]);
        t.write("other.txt", "two\n");
        // Inside the box folder too: an untracked file and a modified tracked one are not ours.
        t.write(&format!("{DIR}/peer-new.md"), "peer\n");
        t.write(&format!("{DIR}/old.md"), "changed\n");
        let entry = new_entry(&t, "2026-11-18-first.md");

        let out = t.commit(&[&entry], &[]);
        let CommitOutcome::Committed { sha, paths } = out else {
            panic!("{out:?}");
        };
        assert_eq!(paths, std::slice::from_ref(&entry));
        assert_eq!(sha, t.g(&["rev-parse", "HEAD"]));
        assert_eq!(t.g(&["show", "--name-only", "--format=", "HEAD"]), entry);
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "peer.txt");
        assert_eq!(
            t.g(&["diff", "--name-only"]),
            format!("{DIR}/old.md\nother.txt")
        );
        assert_eq!(
            t.g(&["ls-files", "--others", "--exclude-standard", "--", DIR]),
            format!("{DIR}/peer-new.md")
        );
        assert_eq!(t.g(&["status", "--porcelain", "--", &entry]), "");
        let body = t.g(&["log", "-1", "--format=%B"]);
        let (text, trailer) = body.rsplit_once("\n\n").unwrap();
        assert_eq!(
            text,
            "docs(trackers): l: file filed 1 entry\n\n2026-11-18-first"
        );
        assert!(trailer.starts_with("Codescout-Box-Run: "), "{trailer}");
        assert_eq!(trailer.len(), "Codescout-Box-Run: ".len() + 32);
        // The trailer is one git itself reads.
        assert_eq!(
            t.g(&[
                "log",
                "-1",
                "--format=%(trailers:key=Codescout-Box-Run,valueonly)"
            ]),
            trailer["Codescout-Box-Run: ".len()..]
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
    fn it_does_not_commit_a_batched_box() {
        let t = repo_with_readme(&readme_line("commit: batched\n"));
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(reason.contains("batched"), "{reason}");
        assert!(reason.contains("box flush"), "{reason}");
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
    fn it_does_not_commit_an_entry_while_the_collection_readme_is_untracked() {
        let t = repo(true);
        let readme = format!("{DIR}/readme.md");
        t.g(&["rm", "-q", "--cached", &readme]);
        t.g(&["commit", "-q", "-m", "untrack the readme"]);
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(reason.contains(&readme), "{reason}");
        assert!(reason.contains("commit it first"), "{reason}");
        assert_eq!(t.state(), before);
    }

    /// The start of the command that commits `paths`, as a run away from the root prints it: the tests
    /// run in the folder of the crate, not in the repository of `t`.
    fn add_line(t: &T, paths: &[&str]) -> String {
        let git = format!("git -C {}", t.repo.path().display());
        format!("{git} add -- {} && {git} commit", paths.join(" "))
    }

    // An agent that wrote the readme by hand has no commit line of `codescout box new` to run. The
    // refusal names the one line that commits the readme with the entry it blocks.
    // docs/boxes/quality/frictions/2026-12-13-box-add-into-a-collection-whose-readme-is-not-committed.md
    #[test]
    fn the_refusal_for_an_untracked_readme_prints_the_line_that_commits_it_with_the_entry() {
        let t = repo(true);
        let readme = format!("{DIR}/readme.md");
        t.g(&["rm", "-q", "--cached", &readme]);
        t.g(&["commit", "-q", "-m", "untrack the readme"]);
        let entry = new_entry(&t, "n.md");
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(
            reason.contains(&add_line(&t, &[&readme, &entry])),
            "the reason must print the line to run: {reason}"
        );
        assert!(
            reason.contains(&format!("-- {readme} {entry}")),
            "the commit names its pathspec: {reason}"
        );
    }

    #[test]
    fn it_does_not_commit_an_entry_while_the_box_readme_is_untracked() {
        let t = repo(true);
        let box_readme = "docs/boxes/l/readme.md";
        t.write(box_readme, "---\nkind: box\n---\n");
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(reason.contains(box_readme), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[test]
    fn when_both_box_and_collection_readmes_are_untracked_the_refusal_commits_both() {
        let t = repo(true);
        let coll_readme = format!("{DIR}/readme.md");
        let box_readme = "docs/boxes/l/readme.md";
        t.g(&["rm", "-q", "--cached", &coll_readme]);
        t.g(&["commit", "-q", "-m", "untrack collection readme"]);
        t.write(box_readme, "---\nkind: box\n---\n");
        let entry = new_entry(&t, "n.md");
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(
            reason.contains(&format!("{box_readme}, {coll_readme} are not committed")),
            "{reason}"
        );
        assert!(
            reason.contains(&add_line(&t, &[box_readme, &coll_readme, &entry])),
            "{reason}"
        );
        assert!(
            reason.contains(&format!("-- {box_readme} {coll_readme} {entry}")),
            "{reason}"
        );
    }

    #[test]
    fn uppercase_readme_is_recognized_when_committed_and_named_accurately_when_untracked() {
        let t = repo(true);
        let lower = format!("{DIR}/readme.md");
        let upper = format!("{DIR}/README.md");
        t.g(&["rm", "-q", &lower]);
        t.write(&upper, &readme(true));
        t.g(&["commit", "-q", "-m", "remove lowercase readme"]);

        let entry = new_entry(&t, "n.md");
        let reason = not_committed(t.commit(&[&entry], &[]));
        assert!(reason.contains(&upper), "{reason}");
        assert!(
            reason.contains(&add_line(&t, &[&upper, &entry])),
            "{reason}"
        );

        t.g(&["add", "--", &upper]);
        t.g(&[
            "commit",
            "-q",
            "-m",
            "commit uppercase readme",
            "--",
            &upper,
        ]);
        assert!(matches!(
            t.commit(&[&entry], &[]),
            CommitOutcome::Committed { .. }
        ));
    }

    // mutation: drop `--full-tree` from `git ls-tree` in `holds_readme`; running from a
    // subdirectory root then filters out the tree entries and falsely reports `README.md` missing.
    #[test]
    fn holds_readme_recognizes_uppercase_readme_from_a_subdirectory_root() {
        let t = repo(true);
        let upper = format!("sub/{DIR}/README.md");
        t.write(&upper, &readme(true));
        t.g(&["add", "--", &upper]);
        t.g(&[
            "commit",
            "-q",
            "-m",
            "add subdir uppercase readme",
            "--",
            &upper,
        ]);
        let base = t.g(&["rev-parse", "HEAD"]);
        let sub = t.repo.path().join("sub");
        let git = Git {
            root: &sub,
            ..t.git()
        };
        assert_eq!(
            uncommitted_readmes(&git, DIR, Some(&base)).unwrap(),
            Vec::<String>::new()
        );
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

    #[cfg(unix)] // a symbolic link needs the unix `symlink` call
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
        assert!(t
            .g(&["log", "-1", "--format=%B"])
            .starts_with("docs(trackers): l: file filed 2 entries\n\na\nb\n\nCodescout-Box-Run: "),);
    }

    #[test]
    fn the_message_counts_the_entries_and_the_attached_files_apart() {
        let dir = "docs/boxes/l/l";
        let paths = [
            format!("{dir}/2026-11-24-e.md"),
            format!("{dir}/files/2026-11-24-e/a.pdf"),
            format!("{dir}/files/2026-11-24-e/notes.md"),
        ];
        assert_eq!(
            message("l", "add", &paths, "n"),
            "docs(trackers): l: add filed 1 entry + 2 files\n\n2026-11-24-e\n\nCodescout-Box-Run: n\n"
        );
        assert!(message("l", "add", &paths[..2], "n")
            .starts_with("docs(trackers): l: add filed 1 entry + 1 file\n\n2026-11-24-e\n\n"));
    }

    #[cfg(unix)] // the hook is made executable with a unix mode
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
    fn a_peer_commit_between_the_private_index_and_the_commit_is_not_lost() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        // Advance HEAD immediately before our guarded ref update.
        let inject = |first: &str| {
            if first == "update-ref" && !peer.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("HEAD moved"), "{reason}");
        assert!(reason.contains("nothing was committed"), "{reason}");
        assert_eq!(t.g(&["rev-list", "--count", "HEAD"]), "2");
        // The tip is the peer's commit with its file intact, and the entry is untracked.
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "peer");
        assert_eq!(
            t.g(&["ls-tree", "--name-only", "HEAD", "peer.txt"]),
            "peer.txt"
        );
        assert_eq!(
            t.g(&["status", "--porcelain", "--", &entry]),
            format!("?? {entry}")
        );
    }
    /// A hook of this repository, executable.
    pub(in crate::cli::boxes) fn hook(t: &T, name: &str, script: &str) {
        let path = t.repo.path().join(".git/hooks").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        #[cfg(unix)] // `from_mode` exists only on unix
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn box_commit_checks_git_operations_in_non_utf8_paths() {
        use std::os::unix::ffi::OsStrExt;
        let temp = tempfile::tempdir().unwrap();
        let parent = temp
            .path()
            .join(std::ffi::OsStr::from_bytes(b"repo-\xff\n"));
        std::fs::create_dir(&parent).unwrap();
        let t = repo_with_readme_at(tempfile::tempdir_in(parent).unwrap(), &readme(true));
        let base = t.g(&["rev-parse", "HEAD"]);
        let marker = t.repo.path().join(".git/MERGE_HEAD");
        std::fs::write(&marker, format!("{base}\n")).unwrap();
        let entry = new_entry(&t, "n.md");

        let out = t.commit(&[&entry], &[]);

        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("MERGE_HEAD"), "{reason}");
        assert_eq!(t.g(&["rev-parse", "HEAD"]), base);

        std::fs::remove_file(marker).unwrap();
        let out = t.commit(&[&entry], &[]);
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_commit_hook_cannot_change_the_prepared_tree() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let before = t.state();
        hook(
            &t,
            "pre-commit",
            "git update-index --force-remove -- other.txt",
        );

        let out = t.commit(&[&entry], &[]);

        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(
            reason.contains("a commit hook changed the prepared tree"),
            "{reason}"
        );
        assert_eq!(t.state(), before);
    }

    #[cfg(unix)]
    #[test]
    fn configured_signing_failure_refuses_to_publish() {
        let t = repo(true);
        t.g(&["config", "commit.gpgsign", "true"]);
        t.g(&["config", "gpg.program", "/codescout-test-no-such-signer"]);
        let entry = new_entry(&t, "n.md");
        let before = t.state();

        let out = t.commit(&[&entry], &[]);

        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("sign"), "{reason}");
        assert_eq!(t.state(), before);
    }

    #[cfg(unix)]
    #[test]
    fn box_commits_leave_the_checkout_commit_message_alone() {
        for flush in [false, true] {
            let t = repo(true);
            let shared_message = t.repo.path().join(".git/COMMIT_EDITMSG");
            std::fs::write(&shared_message, "a separate commit's message\n").unwrap();
            hook(
                &t,
                "prepare-commit-msg",
                "test \"$2\" = message || exit 1\nprintf 'Session-Id: box-test\\n' >> \"$1\"",
            );
            hook(
                &t,
                "pre-commit",
                "test \"$GIT_AUTHOR_NAME\" = t && test \"$GIT_AUTHOR_EMAIL\" = t@example.com && printf '%s\\n' \"$GIT_AUTHOR_DATE\" > hook-author-date",
            );
            hook(&t, "post-commit", "git rev-parse HEAD > published-head");
            let entry = new_entry(&t, "n.md");
            t.write("peer.txt", "peer\n");
            t.g(&["add", "peer.txt"]);

            let result = if flush {
                let staged = [id_of(&t, "recorded entry\n", &entry)];
                commit_blobs_by(&t.git(), &staged, &[]).unwrap()
            } else {
                t.commit(&[&entry], &[])
            };

            let CommitOutcome::Committed { sha, ref paths } = result else {
                panic!("{result:?}");
            };
            assert_eq!(paths, std::slice::from_ref(&entry));
            assert_eq!(sha, t.g(&["rev-parse", "HEAD"]));
            assert_eq!(t.g(&["show", "--name-only", "--format=", &sha]), entry);
            assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "peer.txt");
            assert_eq!(
                std::fs::read_to_string(t.repo.path().join("published-head"))
                    .unwrap()
                    .trim(),
                sha
            );
            let author_date =
                std::fs::read_to_string(t.repo.path().join("hook-author-date")).unwrap();
            assert_eq!(
                author_date.split_once(' ').unwrap().0,
                format!("@{}", t.g(&["log", "-1", "--format=%at"]))
            );
            let message = t.g(&["log", "-1", "--format=%B"]);
            assert!(message.contains("Session-Id: box-test"), "{message}");
            assert!(message.contains("Codescout-Box-Run: "), "{message}");
            assert_eq!(
                std::fs::read_to_string(&shared_message).unwrap(),
                "a separate commit's message\n",
                "flush={flush}"
            );
        }
    }

    #[test]
    fn a_hook_that_appends_a_trailer_does_not_hide_our_commit() {
        let t = repo(true);
        hook(
            &t,
            "prepare-commit-msg",
            "printf 'Session-Id: abc\\n' >> \"$1\"",
        );
        let entry = new_entry(&t, "n.md");
        let out = t.commit(&[&entry], &[]);
        let CommitOutcome::Committed { sha, .. } = out else {
            panic!("{out:?}");
        };
        assert_eq!(sha, t.g(&["rev-parse", "HEAD"]));
        let body = t.g(&["log", "-1", "--format=%B"]);
        assert!(body.contains("Session-Id: abc"), "{body}");
        assert!(body.contains("Codescout-Box-Run: "), "{body}");
    }

    /// Remove the hooks of the repository: the peer's own commit is not what is under test.
    fn hook_off(t: &T) {
        let dir = t.repo.path().join(".git/hooks");
        for e in std::fs::read_dir(dir).unwrap() {
            std::fs::remove_file(e.unwrap().path()).unwrap();
        }
    }

    #[test]
    fn a_hook_that_removes_the_nonce_leaves_the_commit_published() {
        let t = repo(true);
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        let entry = new_entry(&t, "n.md");
        let out = t.commit(&[&entry], &[]);
        let CommitOutcome::CommitStands { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("removed the box run trailer"), "{reason}");
        assert!(reason.contains(&t.g(&["rev-parse", "HEAD"])), "{reason}");
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "rewritten");
        assert_eq!(t.g(&["rev-list", "--count", "HEAD"]), "2");
        // The shared index was brought in line: the entry is tracked and clean, not `D ` + `??`.
        assert_eq!(t.g(&["status", "--porcelain", "--", &entry]), "");
        // A peer's next plain commit of an unrelated staged file leaves the entry alone.
        t.write("peer.txt", "peer\n");
        t.g(&["add", "peer.txt"]);
        hook_off(&t);
        t.g(&["commit", "-q", "-m", "peer"]);
        assert_eq!(
            t.g(&["show", "--name-only", "--format=", "HEAD"]),
            "peer.txt"
        );
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", &entry]), entry);
    }

    #[test]
    fn a_peer_commit_with_our_subject_is_not_mistaken_for_ours() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        // After our commit, before the lookup: a peer's commit with the very same subject lands on
        // top. It is the newest commit with that subject, so a lookup by subject would name it.
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&[
                    "commit",
                    "-q",
                    "-m",
                    "docs(trackers): l: file filed 1 entry",
                    "--",
                    "peer.txt",
                ]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::Committed { sha, .. } = out else {
            panic!("{out:?}");
        };
        // Ours is the commit under the peer's tip, and it holds the entry.
        assert_eq!(sha, t.g(&["rev-parse", "HEAD~1"]));
        assert_eq!(t.g(&["show", "--name-only", "--format=", &sha]), entry);
    }

    #[test]
    fn a_stand_whose_path_is_gone_from_head_lists_it_nowhere() {
        let t = repo(true);
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        let entry = new_entry(&t, "n.md");
        let peer = std::cell::Cell::new(false);
        // After our commit, before the lookup: a peer commit deletes the entry from the tip. Our
        // commit still stands (its parent is the base), but `HEAD` no longer holds the entry.
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.g(&["add", &entry]);
                t.g(&["rm", "-q", "--cached", &entry]);
                t.g(&["commit", "-q", "-m", "peer deletes the entry"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::CommitStands { reason, paths } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("removed the box run trailer"), "{reason}");
        assert!(paths.is_empty(), "{paths:?}");
        // No path was staged for a file that no commit holds, and the file is still on disk.
        assert_eq!(t.g(&["ls-files", "--", &entry]), "");
        assert!(t.repo.path().join(&entry).is_file());
    }

    #[cfg(unix)] // the git wrapper is made executable with a unix mode
    #[test]
    fn a_git_that_stops_working_after_the_commit_does_not_read_as_not_committed() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        // Remove the Git wrapper after publication, before the post-commit notification.
        let real = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8_lossy(&real.stdout).trim().to_string();
        let bin = tempfile::tempdir().unwrap();
        let wrapper = bin.path().join("git");
        std::fs::write(&wrapper, format!("#!/bin/sh\nexec {real} \"$@\"\n")).unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let inject = |first: &str| {
            if first == "published" {
                let _ = std::fs::remove_file(&wrapper);
            }
        };
        let mut git = t.git();
        git.set.push(("PATH".into(), bin.path().into()));
        git.before = Some(&inject);
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::CommitStands { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(
            reason.contains("post-commit hook could not run"),
            "{reason}"
        );
        assert!(reason.contains(&t.g(&["rev-parse", "HEAD"])), "{reason}");
    }

    #[test]
    fn a_head_that_moved_before_the_commit_is_caught_by_the_precheck() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        let inject = |first: &str| {
            if first == "write-tree" && !peer.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::Failed { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("nothing was committed"), "{reason}");
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "peer");
    }

    #[test]
    fn a_git_that_cannot_start_is_an_error_and_not_a_refusal() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let empty = tempfile::tempdir().unwrap();
        let mut git = t.git();
        git.set.push(("PATH".into(), empty.path().into()));
        let err = t.commit_by(&git, &[&entry], &[]).unwrap_err();
        assert!(format!("{err:#}").contains("cannot run git"), "{err:#}");
    }

    #[test]
    fn the_shared_index_update_is_retried_while_a_peer_holds_the_lock() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let lock = t.repo.path().join(".git/index.lock");
        std::fs::write(&lock, "").unwrap();
        // `update-index` runs once on the private index, then on the shared one: the peer lets go
        // of the lock before the third.
        let seen = std::cell::Cell::new(0);
        let inject = |first: &str| {
            if first == "update-index" {
                seen.set(seen.get() + 1);
                if seen.get() == 3 {
                    std::fs::remove_file(&lock).unwrap();
                }
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        assert_eq!(seen.get(), 3, "the second try of the shared index worked");
        assert_eq!(t.g(&["status", "--porcelain", "--", &entry]), "");
    }

    #[test]
    fn the_warning_names_the_command_that_finishes_the_job() {
        let text = finish_by_hand("abc", "locked", &["d/a.md".into(), "my dir/it's.md".into()]);
        assert!(
            text.contains("git update-index --add -- 'd/a.md' 'my dir/it'\\''s.md'"),
            "{text}"
        );
    }

    #[test]
    fn the_success_path_does_not_stage_an_entry_a_peer_deleted_before_the_sync() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let peer = std::cell::Cell::new(false);
        // After our commit, before the lookup: a peer commit deletes the entry from the tip. Our
        // commit is still found (its parent is the base) and the outcome is `Committed`.
        let inject = |first: &str| {
            if first == "published" && !peer.replace(true) {
                t.g(&["add", &entry]);
                t.g(&["rm", "-q", "--cached", &entry]);
                t.g(&["commit", "-q", "-m", "peer deletes the entry"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        assert!(matches!(out, CommitOutcome::Committed { .. }), "{out:?}");
        // No path was staged for a file that no commit holds.
        assert_eq!(t.g(&["ls-files", "--", &entry]), "");
    }

    #[cfg(unix)] // a symbolic link needs the unix `symlink` call
    #[test]
    fn a_git_component_and_a_symlinked_folder_are_refused() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        t.write(&format!("{DIR}/.git/y.md"), "y\n");
        t.write(&format!("{DIR}/real/x.md"), "x\n");
        std::os::unix::fs::symlink("real", t.repo.path().join(format!("{DIR}/link"))).unwrap();
        let before = t.state();
        let reason = not_committed(t.commit(&[&entry, &format!("{DIR}/.git/y.md")], &[]));
        assert!(reason.contains(".git component"), "{reason}");
        let reason = not_committed(t.commit(&[&entry, &format!("{DIR}/.GIT/y.md")], &[]));
        assert!(reason.contains(".git component"), "{reason}");
        let reason = not_committed(t.commit(&[&entry, &format!("{DIR}/link/x.md")], &[]));
        assert!(
            reason.contains(&format!("{DIR}/link is a symbolic link")),
            "{reason}"
        );
        assert_eq!(t.state(), before);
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
