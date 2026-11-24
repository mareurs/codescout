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

use super::batch::Blob;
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
    /// No commit of ours exists. For `commit_with`: `git` refused it (a hook said no, for one), or
    /// it was undone because `HEAD` moved under it; `HEAD` and the shared index are as before and
    /// the files stay in the working tree, untracked. For `commit_blobs`: the same, or a blob could
    /// not be staged; nothing was committed or staged, and the records stay. The dispatcher exits
    /// non-zero.
    Failed { reason: String, paths: Vec<String> },
    /// `git commit` succeeded and the step then went wrong (our commit cannot be identified, a
    /// `git` run could not start, the undo found a later peer commit on top). The commit is in
    /// the history, so the dispatcher must not call it "not committed" or invite a second run.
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
    fn run(&self, args: &[&str], index: Option<&Path>) -> Result<Output> {
        self.command(args, index).output().context("cannot run git")
    }

    /// [`Git::run`] with `input` on the child's standard input, written from a thread of its own
    /// so a child that writes before it has read everything cannot block the run.
    fn run_input(&self, args: &[&str], index: Option<&Path>, input: &str) -> Result<Output> {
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
                let _ = stdin.write_all(input.as_bytes());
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
        .partition(|p| crate::librarian::lifecycle::layout::entry_files_of(p).is_some());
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

/// The reason when the cheap pre-check finds `HEAD` away from `base`, before the commit starts.
fn moved_before_commit(base: &str) -> String {
    format!("{HEAD_MOVED} during the commit (it was {base}); nothing was committed")
}

/// The start of every reason that says `HEAD` moved and nothing was committed: the check against
/// the judged base in `commit_blobs`, the pre-check before the commit starts, and the undo of a
/// commit built on a stale `HEAD`. The outcome kinds differ (`NotCommitted`, `Failed`); the one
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

/// Where a commit that `git commit` made stands, relative to the `base` it was built on.
enum Landed {
    /// Our commit sits directly on `base`.
    OnBase { sha: String },
    /// It was built on a `HEAD` that moved, and the undo put the peer's tip back.
    Undone { reason: String },
    /// Our commit is in the history and something went wrong: it cannot be identified, a `git`
    /// run could not start, or the undo found a later peer commit on top.
    Stands { reason: String },
}

/// Find the commit carrying the nonce trailer `nonce` and undo it when it is not built on `base`.
///
/// From the first call the commit stands (or may stand): a `git` that cannot start must not read
/// as "not committed". `HEAD` may by now be a peer's later commit, and `git commit` cannot print
/// the full id of what it made, so OUR commit is the one carrying the nonce trailer, and only that.
fn land(git: &Git, base: &str, nonce: &str) -> Landed {
    let stood = |what: &str, e: anyhow::Error| Landed::Stands {
        reason: format!("git commit succeeded; then {what} could not run: {e:#}; check git log"),
    };
    let log = match git.run(&["log", "-n", "50", "--format=%x01%H%x09%P%n%B"], None) {
        Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
        Err(e) => return stood("git log", e),
    };
    let trailer = format!("{NONCE_KEY}: {nonce}");
    let ours = log.split('\x01').find_map(|record| {
        let (head, body) = record.split_once('\n')?;
        body.lines().any(|l| l.trim_end() == trailer).then(|| {
            let (sha, parents) = head.split_once('\t').unwrap_or((head, ""));
            let first_parent = parents.split(' ').next().unwrap_or("");
            (sha.to_string(), first_parent.to_string())
        })
    });
    let Some((sha, parent)) = ours else {
        return Landed::Stands {
            reason: "git commit succeeded but its commit cannot be identified (a hook may have \
                     rewritten the message); check git log"
                .into(),
        };
    };
    if parent == base {
        return Landed::OnBase { sha };
    }
    // Built on a HEAD that moved after the private index was read: the tree lacks the peer's
    // work. Put the peer's tip back, only while HEAD is still our commit.
    let undo = match git.run(
        &[
            "update-ref",
            "-m",
            "codescout box: undo a commit built on a stale HEAD",
            "HEAD",
            &parent,
            &sha,
        ],
        None,
    ) {
        Ok(out) => out,
        Err(e) => return stood("the undo", e),
    };
    if undo.status.success() {
        return Landed::Undone {
            reason: format!(
                "{HEAD_MOVED} during the commit (expected parent {base}, found {parent}); \
                 commit {sha} was undone"
            ),
        };
    }
    let outcome = not_undone(git, base, &parent, &sha, &said(&undo));
    Landed::Stands {
        reason: format!(
            "the commit was built on a HEAD that moved (expected parent {base}, found {parent}); \
             commit {sha} was {outcome}"
        ),
    }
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
/// (repo-relative). See the module doc.
pub fn commit_new_entries(
    root: &Path,
    dir: &str,
    schema: &CollectionSchema,
    key: &str,
    verb: &str,
    run: &VerbRun,
) -> Result<CommitOutcome> {
    commit_with(&Git::new(root), dir, schema, key, verb, run)
}

fn commit_with(
    git: &Git,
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

    // Cheap pre-check; it narrows the window, the check after the commit closes it.
    if resolve_head(git)?.as_deref() != Some(base.as_str()) {
        return failed(moved_before_commit(&base));
    }
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let msg = message(key, verb, &paths, &nonce);
    let committed = step(&["commit", "-m", &msg])?;
    if !committed.status.success() {
        return failed(format!("git commit refused: {}", said(&committed)));
    }

    let sha = match land(git, &base, &nonce) {
        Landed::OnBase { sha } => sha,
        Landed::Undone { reason } => return failed(reason),
        Landed::Stands { reason } => return stands(reason),
    };

    // The commit stands. The shared index gets the same entries so `git status` shows them clean:
    // only the paths `HEAD` holds, a peer's commit may have removed one since. When it fails the
    // warning is printed and the commit is not undone.
    let held = held_in_head(git, &paths);
    sync_shared_index(git, &held, Some(&sha));
    Ok(CommitOutcome::Committed { sha, paths })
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
/// `Blob::Absent` is removed. The same base, nonce trailer and undo as `commit_with` protect the
/// commit from a peer's commit on the same branch.
///
/// `base` is the commit the caller judged the paths against. When `HEAD` is not `base`, nothing is
/// committed: the outcome is `NotCommitted` with a reason for which [`head_moved`] holds.
///
/// The message is `subject`, `body`, then the trailers: `Co-Authored-Session-Id` once for each
/// distinct non-empty entry of `co_authors`, and the nonce trailer that names the commit. The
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

    if resolve_head(git)?.as_deref() != Some(base.as_str()) {
        return failed(moved_before_commit(&base));
    }
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let msg = batch_message(subject, body, &who, &nonce);
    // The message goes in on stdin: one argument is capped at 128 KiB, and a body that lists
    // hundreds of paths can pass that.
    let committed = git.run_input(&["commit", "-F", "-"], Some(&index), &msg)?;
    if !committed.status.success() {
        return failed(format!("git commit refused: {}", said(&committed)));
    }
    let sha = match land(git, &base, &nonce) {
        Landed::OnBase { sha } => sha,
        Landed::Undone { reason } => return failed(reason),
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

/// The text for a commit of ours that stands on top of a peer's commit (`parent`) because the undo
/// found a later peer commit on the tip, so nothing was rewound. Names the peer commits whose
/// changes ours reverts and the commands that put those changes back.
fn not_undone(git: &Git, base: &str, parent: &str, sha: &str, why: &str) -> String {
    let range = format!("{base}..{parent}");
    let peers = match git.run(&["log", "--format=%h", &range], None) {
        Ok(out) if out.status.success() => {
            let listed = String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            (!listed.is_empty()).then_some(listed)
        }
        _ => None,
    }
    .unwrap_or_else(|| parent[..parent.len().min(12)].to_string());
    // `-z` keeps odd names unquoted; `--no-renames` lists a rename as a delete plus an add, so the
    // old path our commit re-added is named. The output is read as bytes: a name that is not UTF-8
    // cannot be written into a command, so the whole list is refused and none is named in part.
    let diff = ["diff", "-z", "--name-only", "--no-renames"];
    let list = || -> Option<Vec<String>> {
        let mut args: Vec<&str> = diff.to_vec();
        args.push("--relative");
        args.extend([base, parent]);
        let out = git.run(&args, None).ok().filter(|o| o.status.success())?;
        out.stdout
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8(p.to_vec()).ok())
            .collect()
    };
    let Some(listed) = list() else {
        return format!(
            "NOT undone ({why}); commit {sha} reverts the changes of {peers} on the tip. the paths \
             of that commit could not be listed: run git diff --name-only {base} {parent}"
        );
    };
    if listed.is_empty() {
        // The diff ran and found nothing: the peer commits changed no path.
        return format!(
            "NOT undone ({why}); commit {sha} sits on top of {peers}, which changed no path, so it \
             reverts nothing; a commit is not needed"
        );
    }
    // A box root below the repository top lists only the paths under it; the rest is counted.
    // The names are only counted, so a name that is not UTF-8 counts as one like any other.
    // Needs git 2.28 or later (the `--no-relative` option); on a git that does not know it the call
    // fails and the count falls back to the `could not be counted` note.
    let full = {
        let mut args: Vec<&str> = diff.to_vec();
        args.push("--no-relative");
        args.extend([base, parent]);
        git.run(&args, None)
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                o.stdout
                    .split(|b| *b == 0)
                    .filter(|p| !p.is_empty())
                    .count()
            })
    };
    let outside = full.map(|all| all.saturating_sub(listed.len()));
    // A path the peer commit deleted is not in `parent`: `git restore --source` would fail on it.
    let (present, deleted): (Vec<String>, Vec<String>) = listed.into_iter().partition(|p| {
        git.succeeds(&["cat-file", "-e", &format!("{parent}:./{p}")], None)
            .unwrap_or(true)
    });
    let quoted = |ps: &[String]| {
        ps.iter()
            .map(|p| quote_path(p))
            .collect::<Vec<_>>()
            .join(" ")
    };
    // The commit comes last and names every path, so a deletion staged by `git rm` is committed with
    // the restored files and a peer's other staged files stay out.
    let mut steps = Vec::new();
    if !present.is_empty() {
        steps.push(format!(
            "git --literal-pathspecs restore --source {parent} --staged --worktree -- {}",
            quoted(&present)
        ));
    }
    if !deleted.is_empty() {
        steps.push(format!(
            "git --literal-pathspecs rm -q --ignore-unmatch -- {}",
            quoted(&deleted)
        ));
    }
    let all: Vec<String> = present.iter().chain(&deleted).cloned().collect();
    steps.push(format!(
        "git --literal-pathspecs commit -m \"restore the changes of {peers}\" -- {}",
        quoted(&all)
    ));
    let mut notes = Vec::new();
    if !present.is_empty() {
        notes.push(
            "The restore replaces your working-tree copy of the restored paths with the copy in \
             the peer commit."
                .to_string(),
        );
    }
    if !deleted.is_empty() {
        notes.push("The peer deleted the paths of the git rm step.".to_string());
    }
    match outside {
        Some(0) => {}
        Some(n) => notes.push(format!(
            "{n} more changed paths are outside this folder; list them with git diff \
             --name-only {base} {parent}."
        )),
        None => notes.push(format!(
            "Paths outside this folder could not be counted; list them with git diff \
             --name-only {base} {parent}."
        )),
    }
    format!(
        "NOT undone ({why}); commit {sha} reverts the changes of {peers} on the tip. Repair: {}. {}",
        steps.join("; "),
        notes.join(" ")
    )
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

    const DIR: &str = "docs/trackers/ledgers/l";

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
            commit_with(git, DIR, &self.schema(), "l", "file", &run)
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
    fn commit_blobs_sends_a_message_longer_than_one_argument_on_stdin() {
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
    fn commit_blobs_undoes_a_commit_built_on_a_moved_head() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        let inject = |first: &str| {
            if first == "commit" && !peer.replace(true) {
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
        assert!(reason.contains("was undone"), "{reason}");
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
    fn commit_blobs_finds_its_own_commit_by_the_nonce_under_a_peer_commit_with_the_same_subject() {
        let t = repo(true);
        let path = format!("{DIR}/old.md");
        let staged = [id_of(&t, "recorded\n", &path)];
        t.write("peer.txt", "peer\n");
        let peer = std::cell::Cell::new(false);
        let inject = |first: &str| {
            if first == "log" && !peer.replace(true) {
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
            if first == "log" && !peer.replace(true) {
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
        assert!(reason.contains("cannot be identified"), "{reason}");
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
            if first == "log" && !peer.replace(true) {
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
            if first == "log" && !peer.replace(true) {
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
        let dir = "docs/trackers/ledgers/l";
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
        // The peer commits `peer.txt` right before our `git commit` starts, after the private index
        // was built from the old tip: the window the commit of the private index has.
        let inject = |first: &str| {
            if first == "commit" && !peer.replace(true) {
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
        assert!(reason.contains("was undone"), "{reason}");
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
    fn a_hook_that_rewrites_the_message_makes_the_commit_unidentifiable_and_it_stays() {
        let t = repo(true);
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        let entry = new_entry(&t, "n.md");
        let out = t.commit(&[&entry], &[]);
        let CommitOutcome::CommitStands { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("cannot be identified"), "{reason}");
        assert!(reason.contains("check git log"), "{reason}");
        // Its parent is the base, so nothing was undone: the commit is the tip.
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
            if first == "log" && !peer.replace(true) {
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
    fn the_undo_is_a_compare_and_swap_and_does_not_rewind_a_later_peer_commit() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        t.write("peer.txt", "peer\n");
        t.write("peer2.txt", "peer2\n");
        let state = std::cell::Cell::new(0);
        let inject = |first: &str| {
            if first == "commit" && state.get() == 0 {
                state.set(1);
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
            // Right before the undo: a second peer commit lands on top of our stale commit.
            if first == "log" && state.get() == 1 {
                state.set(2);
                t.g(&["add", "peer2.txt"]);
                t.g(&["commit", "-q", "-m", "peer two", "--", "peer2.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let count = { t.g(&["rev-list", "--count", "HEAD"]) };
        let base = t.g(&["rev-parse", "HEAD"]);
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::CommitStands { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("NOT undone"), "{reason}");
        // The message says what to do: the peer commits that are reverted, and the repair that
        // restores the peer's paths from the first of them.
        let parent = t.g(&["rev-parse", "HEAD~2"]);
        let short = t.g(&["log", "--format=%h", &format!("{base}..{parent}")]);
        assert_eq!(short.lines().count(), 1, "{short}");
        assert!(
            reason.contains(&format!("reverts the changes of {short} on the tip")),
            "{reason}"
        );
        assert!(
            reason.contains(&format!(
                "git --literal-pathspecs restore --source {parent} --staged --worktree -- 'peer.txt'; git --literal-pathspecs commit -m \"restore the changes of {short}\" -- 'peer.txt'. The restore replaces your working-tree copy of the restored paths with the copy in the peer commit."
            )),
            "{reason}"
        );
        assert!(!reason.contains("git checkout"), "{reason}");
        assert_eq!(t.g(&["log", "-1", "--format=%s"]), "peer two");
        // base + peer + ours + peer two.
        assert_eq!(
            t.g(&["rev-list", "--count", "HEAD"]),
            (count.parse::<u32>().unwrap() + 3).to_string()
        );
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
            if first == "log" && !peer.replace(true) {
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
        assert!(reason.contains("cannot be identified"), "{reason}");
        assert!(paths.is_empty(), "{paths:?}");
        // No path was staged for a file that no commit holds, and the file is still on disk.
        assert_eq!(t.g(&["ls-files", "--", &entry]), "");
        assert!(t.repo.path().join(&entry).is_file());
    }

    #[test]
    fn the_repair_text_quotes_paths_and_says_what_to_do_about_a_deleted_one() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        let odd = "my peer's file.txt";
        let gone = format!("{DIR}/old.md");
        // Names that `git diff --name-only` C-quotes, and a file the peer renames.
        let accent = "caf\u{e9}.txt";
        let dq = "q\"uote.txt";
        t.write("ren.txt", "r\n");
        t.g(&["add", "ren.txt"]);
        t.g(&["commit", "-q", "-m", "ren"]);
        t.write(odd, "peer\n");
        t.write(accent, "peer\n");
        t.write(dq, "peer\n");
        t.write("peer2.txt", "peer2\n");
        let state = std::cell::Cell::new(0);
        let inject = |first: &str| {
            // One peer commit adds odd names, renames a tracked file and deletes another, right
            // before ours.
            if first == "commit" && state.get() == 0 {
                state.set(1);
                t.g(&["add", odd, accent, dq]);
                t.g(&["mv", "ren.txt", "renamed.txt"]);
                t.g(&["rm", "-q", &gone]);
                t.g(&["commit", "-q", "-m", "peer"]);
            }
            // Then a second peer commit lands on top of ours, so the undo is refused.
            if first == "log" && state.get() == 1 {
                state.set(2);
                t.g(&["add", "peer2.txt"]);
                t.g(&["commit", "-q", "-m", "peer two", "--", "peer2.txt"]);
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::CommitStands { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("NOT undone"), "{reason}");
        let parent = t.g(&["rev-parse", "HEAD~2"]);
        let restore =
            format!("git --literal-pathspecs restore --source {parent} --staged --worktree -- ");
        let rm = "git --literal-pathspecs rm -q --ignore-unmatch -- ";
        let at = |needle: &str| {
            reason
                .find(needle)
                .unwrap_or_else(|| panic!("{needle}: {reason}"))
        };
        let restore_at = at(&restore);
        let rm_at = at(rm);
        // The commit is the last step, after the restore and after the removals.
        assert!(
            restore_at < rm_at && rm_at < at("git --literal-pathspecs commit -m"),
            "{reason}"
        );
        assert!(!reason.contains("then commit"), "{reason}");
        assert!(!reason.contains("peer's"), "{reason}");
        let restored = &reason[restore_at..rm_at];
        for p in [
            "'my peer'\\''s file.txt'",
            "'caf\u{e9}.txt'",
            "'q\"uote.txt'",
            "'renamed.txt'",
        ] {
            assert!(restored.contains(p), "{p} not restored: {reason}");
        }
        // The peer's rename deleted `ren.txt`, which our commit re-added: it is removed, not restored.
        let removed = &reason[rm_at..];
        assert!(removed.contains("'ren.txt'"), "{reason}");
        assert!(removed.contains(&format!("'{gone}'")), "{reason}");
        assert!(
            removed.contains("The peer deleted the paths of the git rm step."),
            "{reason}"
        );
        assert!(!reason.contains("\\303"), "{reason}");
    }

    #[cfg(unix)] // the git wrapper is made executable with a unix mode
    #[test]
    fn a_git_that_stops_working_after_the_commit_does_not_read_as_not_committed() {
        let t = repo(true);
        let entry = new_entry(&t, "n.md");
        // `git` on the child's PATH is a wrapper of the real one; the hook deletes it right before
        // the lookup of the commit, so that run cannot start.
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
            if first == "log" {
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
            reason.contains("git commit succeeded; then git log could not run"),
            "{reason}"
        );
        assert!(reason.contains("check git log"), "{reason}");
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
            if first == "log" && !peer.replace(true) {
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

    /// Our commit lands after a first peer commit (`first`) and a second one (`second`) lands on top
    /// of it, so the undo is refused. Returns the reason of the stand.
    fn not_undone_after(t: &T, first: &dyn Fn(), second: &dyn Fn()) -> String {
        let entry = new_entry(t, "n.md");
        let state = std::cell::Cell::new(0);
        let inject = |step: &str| {
            if step == "commit" && state.get() == 0 {
                state.set(1);
                first();
            }
            if step == "log" && state.get() == 1 {
                state.set(2);
                second();
            }
        };
        let git = Git {
            before: Some(&inject),
            ..t.git()
        };
        let out = t.commit_by(&git, &[&entry], &[]).unwrap();
        let CommitOutcome::CommitStands { reason, .. } = out else {
            panic!("{out:?}");
        };
        assert!(reason.contains("NOT undone"), "{reason}");
        reason
    }

    #[test]
    fn the_repair_for_a_peer_that_only_deleted_paths_is_a_rm_and_no_restore() {
        let t = repo(true);
        let gone = format!("{DIR}/old.md");
        t.write("peer2.txt", "peer2\n");
        let reason = not_undone_after(
            &t,
            &|| {
                t.g(&["rm", "-q", &gone]);
                t.g(&["commit", "-q", "-m", "peer deletes"]);
            },
            &|| {
                t.g(&["add", "peer2.txt"]);
                t.g(&["commit", "-q", "-m", "peer two", "--", "peer2.txt"]);
            },
        );
        assert!(
            reason.contains("git --literal-pathspecs rm -q --ignore-unmatch -- "),
            "{reason}"
        );
        assert!(!reason.contains("then commit"), "{reason}");
        assert!(
            reason.contains("git --literal-pathspecs commit -m \"restore the changes of "),
            "{reason}"
        );
        assert!(
            reason.contains("The peer deleted the paths of the git rm step."),
            "{reason}"
        );
        assert!(
            !reason.contains("git --literal-pathspecs restore"),
            "{reason}"
        );
    }

    #[test]
    fn a_diff_that_fails_is_unlistable_and_not_a_peer_that_changed_no_path() {
        let t = repo(true);
        let head = t.g(&["rev-parse", "HEAD"]);
        let zeros = "0".repeat(40);
        // `zeros` resolves to no commit, so `git diff` fails.
        let text = not_undone(&t.git(), &zeros, &head, "abc", "why");
        assert!(text.contains("could not be listed"), "{text}");
        assert!(!text.contains("changed no path"), "{text}");
    }

    #[test]
    fn an_empty_peer_commit_is_named_and_not_called_unlistable() {
        let t = repo(true);
        let reason = not_undone_after(
            &t,
            &|| {
                t.g(&["commit", "-q", "--allow-empty", "-m", "peer empty"]);
            },
            &|| {
                t.g(&["commit", "-q", "--allow-empty", "-m", "peer empty two"]);
            },
        );
        assert!(!reason.contains("could not be listed"), "{reason}");
        assert!(reason.contains("changed no path"), "{reason}");
    }

    // mutation: start the Stands reason with the marker again, so `head_moved` reads it.
    #[test]
    fn a_stand_on_a_moved_head_is_not_a_head_moved_reason() {
        let t = repo(true);
        let reason = not_undone_after(
            &t,
            &|| {
                t.g(&["commit", "-q", "--allow-empty", "-m", "peer empty"]);
            },
            &|| {
                t.g(&["commit", "-q", "--allow-empty", "-m", "peer empty two"]);
            },
        );
        assert!(
            reason.starts_with("the commit was built on a HEAD that moved"),
            "{reason}"
        );
        assert!(
            !head_moved(&reason),
            "a commit that stands is not `moved`: {reason}"
        );
    }

    /// The peer's first commit adds `peer.txt`, a second one lands on top of ours.
    fn peer_adds_peer_txt(t: &T) -> String {
        t.write("peer.txt", "peer\n");
        t.write("peer2.txt", "peer2\n");
        not_undone_after(
            t,
            &|| {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            },
            &|| {
                t.g(&["add", "peer2.txt"]);
                t.g(&["commit", "-q", "-m", "peer two", "--", "peer2.txt"]);
            },
        )
    }

    #[test]
    fn repair_text_has_no_apostrophe_or_parenthesis_in_the_commands() {
        let t = repo(true);
        let reason = peer_adds_peer_txt(&t);
        assert!(!reason.contains("peer's"), "{reason}");
        assert!(
            reason.contains("git --literal-pathspecs commit -m \"restore the changes of "),
            "{reason}"
        );
        let after = reason.split("Repair: ").nth(1).expect(&reason);
        let commands = after.split(". ").next().unwrap();
        assert!(!commands.contains('('), "{reason}");
        // Outside the single quotes of a path there is no `'`.
        let mut open = false;
        for c in commands.chars() {
            if c == '\'' {
                open = !open;
            }
        }
        assert!(!open, "{reason}");
        assert!(
            !commands.replace("'peer.txt'", "").contains('\''),
            "{reason}"
        );
        assert!(
            reason.contains("replaces your working-tree copy"),
            "{reason}"
        );
    }

    #[test]
    fn repair_text_commits_by_pathspec() {
        let t = repo(true);
        let reason = peer_adds_peer_txt(&t);
        let at = reason
            .find("git --literal-pathspecs commit -m")
            .expect(&reason);
        assert!(reason[at..].contains(" -- 'peer.txt'"), "{reason}");
        assert!(!reason.contains("then commit"), "{reason}");
    }

    #[cfg(unix)] // a file name with a raw byte needs the unix `OsStrExt`
    #[test]
    #[cfg_attr(
        target_os = "macos",
        ignore = "APFS refuses a non-UTF-8 file name (EILSEQ); see FS_KEEPS_NON_UTF8_NAMES"
    )]
    fn repair_text_with_a_non_utf8_path_says_could_not_be_listed() {
        use std::os::unix::ffi::OsStrExt;
        let t = repo(true);
        let base = t.g(&["rev-parse", "HEAD"]);
        let name = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
        std::fs::write(t.repo.path().join(name), "x\n").unwrap();
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "peer non-utf8"]);
        let parent = t.g(&["rev-parse", "HEAD"]);
        let text = not_undone(&t.git(), &base, &parent, "abc", "why");
        assert!(text.contains("could not be listed"), "{text}");
        assert!(!text.contains("git --literal-pathspecs restore"), "{text}");
        assert!(
            text.contains(&format!("git diff --name-only {base} {parent}")),
            "{text}"
        );
    }

    #[test]
    fn repair_text_names_paths_outside_a_subdirectory_root() {
        let t = repo(true);
        let base = t.g(&["rev-parse", "HEAD"]);
        t.write("sub/a.txt", "a\n");
        t.write("other/b.txt", "b\n");
        t.g(&["add", "sub/a.txt", "other/b.txt"]);
        t.g(&["commit", "-q", "-m", "peer"]);
        let parent = t.g(&["rev-parse", "HEAD"]);
        let sub = t.repo.path().join("sub");
        let git = Git {
            root: &sub,
            ..t.git()
        };
        let text = not_undone(&git, &base, &parent, "abc", "why");
        assert!(
            text.contains("1 more changed paths are outside this folder"),
            "{text}"
        );
        assert!(
            text.contains(&format!("git diff --name-only {base} {parent}")),
            "{text}"
        );
        assert!(text.contains("'a.txt'"), "{text}");
        assert!(!text.contains("b.txt"), "{text}");
    }
    #[test]
    fn repair_commands_read_paths_literally_and_leave_other_files_alone() {
        let t = repo(true);
        t.write("i.txt", "base\n");
        t.g(&["add", "i.txt"]);
        t.g(&["commit", "-q", "-m", "i"]);
        let base = t.g(&["rev-parse", "HEAD"]);
        // The peer adds a name that is a glob pattern matching `i.txt`.
        t.write("[id].txt", "peer\n");
        t.g(&["add", "[id].txt"]);
        t.g(&["commit", "-q", "-m", "peer"]);
        let parent = t.g(&["rev-parse", "HEAD"]);
        // Our own unstaged edit, and another session's staged file.
        t.write("i.txt", "mine\n");
        t.write("x.txt", "x\n");
        t.g(&["add", "x.txt"]);
        let text = not_undone(&t.git(), &base, &parent, "abc", "why");
        for c in ["restore", "commit"] {
            assert!(
                text.contains(&format!("git --literal-pathspecs {c}")),
                "{text}"
            );
        }
        let commands = text
            .split("Repair: ")
            .nth(1)
            .and_then(|s| s.split(". The ").next())
            .expect(&text);
        let mut sh = Command::new("sh");
        sh.args(["-c", commands]).current_dir(t.repo.path());
        for (k, v) in &t.git().set {
            sh.env(k, v);
        }
        // The pasted commands run `git` in a shell of their own: a hook or a parent git that exports
        // `GIT_INDEX_FILE` and the like must not redirect them.
        for k in &t.git().unset {
            sh.env_remove(k);
        }
        // The assertion below reads git's English text; `LC_ALL=C` makes git ignore `LANGUAGE`,
        // which would otherwise select an installed catalog.
        sh.env("LC_ALL", "C");
        let out = sh.output().unwrap();
        // Positive control: the shell ran the pasted commands. Measured: the shell exits 1 and prints
        // git commit's "no changes added to commit" on stdout, because `commit` ran with the literal
        // path `[id].txt` and had nothing to commit for it. Without these assertions, a shell that ran
        // nothing would leave the checks below true.
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        // `restore` is `;`-joined to `commit`, so the exit status says nothing of it: an empty stderr
        // (measured) shows it did not fail.
        assert!(out.stderr.is_empty(), "{out:?}");
        assert!(stdout.contains("no changes added to commit"), "{stdout}");
        // The glob did not reach `i.txt`: it keeps our edit, is not committed, and `x.txt` stays staged.
        assert_eq!(
            std::fs::read_to_string(t.repo.path().join("i.txt")).unwrap(),
            "mine\n"
        );
        assert_eq!(t.g(&["rev-parse", "HEAD"]), parent);
        assert_eq!(t.g(&["diff", "--cached", "--name-only"]), "x.txt");
    }

    #[test]
    fn the_outside_count_does_not_follow_a_diff_relative_setting() {
        let t = repo(true);
        t.g(&["config", "diff.relative", "true"]);
        let base = t.g(&["rev-parse", "HEAD"]);
        t.write("sub/a.txt", "a\n");
        t.write("other/b.txt", "b\n");
        t.g(&["add", "sub/a.txt", "other/b.txt"]);
        t.g(&["commit", "-q", "-m", "peer"]);
        let parent = t.g(&["rev-parse", "HEAD"]);
        let sub = t.repo.path().join("sub");
        let git = Git {
            root: &sub,
            ..t.git()
        };
        let text = not_undone(&git, &base, &parent, "abc", "why");
        assert!(
            text.contains("1 more changed paths are outside this folder"),
            "{text}"
        );
    }

    #[cfg(unix)] // a file name with a raw byte needs the unix `OsStrExt`
    #[test]
    #[cfg_attr(
        target_os = "macos",
        ignore = "APFS refuses a non-UTF-8 file name (EILSEQ); see FS_KEEPS_NON_UTF8_NAMES"
    )]
    fn a_non_utf8_path_outside_a_subdirectory_root_is_counted() {
        use std::os::unix::ffi::OsStrExt;
        let t = repo(true);
        let base = t.g(&["rev-parse", "HEAD"]);
        t.write("sub/a.txt", "a\n");
        std::fs::create_dir_all(t.repo.path().join("other")).unwrap();
        let name = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
        std::fs::write(t.repo.path().join("other").join(name), "x\n").unwrap();
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "peer"]);
        let parent = t.g(&["rev-parse", "HEAD"]);
        let sub = t.repo.path().join("sub");
        let git = Git {
            root: &sub,
            ..t.git()
        };
        let text = not_undone(&git, &base, &parent, "abc", "why");
        assert!(text.contains("git --literal-pathspecs restore"), "{text}");
        assert!(text.contains("'a.txt'"), "{text}");
        assert!(
            text.contains("1 more changed paths are outside this folder"),
            "{text}"
        );
    }

    #[cfg(unix)] // the git wrapper is made executable with a unix mode
    #[test]
    fn a_full_diff_that_fails_says_the_outside_paths_could_not_be_counted() {
        let t = repo(true);
        let base = t.g(&["rev-parse", "HEAD"]);
        t.write("sub/a.txt", "a\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "peer"]);
        let parent = t.g(&["rev-parse", "HEAD"]);
        // `git` on the child's PATH is a wrapper of the real one that fails a `diff` without
        // `--relative`, which is the run that counts the paths outside the root.
        let real = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8_lossy(&real.stdout).trim().to_string();
        let bin = tempfile::tempdir().unwrap();
        let wrapper = bin.path().join("git");
        std::fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\ncase \" $* \" in\n*\" --relative \"*) ;;\n*\" diff \"*) exit 1 ;;\nesac\nexec {real} \"$@\"\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let sub = t.repo.path().join("sub");
        let mut git = Git {
            root: &sub,
            ..t.git()
        };
        git.set.push(("PATH".into(), bin.path().into()));
        let text = not_undone(&git, &base, &parent, "abc", "why");
        assert!(text.contains("git --literal-pathspecs restore"), "{text}");
        assert!(
            text.contains("Paths outside this folder could not be counted"),
            "{text}"
        );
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
