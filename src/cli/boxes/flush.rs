//! The flush: commit the eligible chains of the batched boxes in one commit.
//!
//! Under the write lock for the whole run, [`flush`] reads every session file, builds one chain
//! per path, takes the chains of the flusher (a session, or a sweep of sessions that are gone),
//! and judges each against `HEAD` and the working file ([`batch::judge`]). The eligible chains go
//! into one commit by recorded blob id ([`commit_blobs`]); a done chain loses its records and is
//! not committed; a stuck chain keeps its records and is reported with the way out.
//!
//! Records leave a session file only for a path that the commit carries or that is done.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use serde::Serialize;

use super::batch::{self, BatchRecord, Blob, Chain, RecordSet, Verdict, BATCH_DIR};
use super::commit::{
    commit_blobs, disk_readme, head_moved, holds_readme, uncommitted_readme_refusal,
    uncommitted_readmes, CommitOutcome, Git, StagedBlob,
};
use super::guard::{stem, BranchGuard, Redo};
use super::liveness::{liveness_from, Liveness};
use super::{BoxArgs, Evaluated, Session};
use crate::cli::hot_view::{one_line, Outcome};

/// Who runs a flush, and so which chains it takes. A chain is taken whole, whatever sessions it
/// holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flusher {
    /// A session at the end of its turn: every chain with a record of `id`, or with a record of
    /// the process `pid` (a record written before `/clear` carries the old id and the same pid).
    Session { id: String, pid: Option<i64> },
    /// Any caller: the chains of sessions that are not live and whose session file has not
    /// changed for [`SWEEP_QUIET`].
    DeadSweep,
}

/// How long the session file of a dead or unknown session stays unchanged before a sweep takes
/// its chains. A registry can call a live session dead; an hour of quiet keeps a sweep off it.
pub const SWEEP_QUIET: Duration = Duration::from_secs(3600);

/// What one flush did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FlushReport {
    /// The commit the flush made, when it made one and knows its id.
    pub sha: Option<String>,
    /// The paths the commit carries; their records are gone.
    pub committed: Vec<String>,
    /// The boxes of the committed paths, sorted, each once.
    pub boxes: Vec<String>,
    /// The paths whose working file already matches `HEAD`: their records are gone, nothing was
    /// committed for them.
    pub done: Vec<String>,
    /// `(path, why)` for each chain the flush left alone; its records stay. `why` names the way out.
    pub stuck: Vec<(String, String)>,
    /// `(session file name, 1-based line)` of each line that is not a record.
    pub torn: Vec<(String, usize)>,
    /// A commit exists and something about it needs a hand: what to check or run.
    pub stands: Option<String>,
    /// The commit step failed: nothing was committed and the records of the eligible chains stay.
    /// The text says why.
    pub failed: Option<String>,
    /// `HEAD` moved after the chains were judged: nothing was committed and every record stays for
    /// the next flush. Not a failure; the text says so and the next flush judges again.
    pub moved: Option<String>,
    /// The spent check of the drift guard could not run, and why. The commit went on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Whether the owner holds a publish hold. Invalid owners and lookup failures
/// count as held so a flush cannot publish a chain whose hold could not be checked.
pub fn hold_exists(root: &Path, sid: &str) -> bool {
    let (namespace, id) = Session::codex_root(sid).map_or(("", sid), |id| ("_codex/", id));
    if !Session::valid_owner_id(id) {
        return true;
    }
    let name = format!("refs/holds/{namespace}{id}");
    match batch::git(root)
        .args(["show-ref", "--exists", &name])
        .output()
    {
        // 0 means the ref exists, 2 means it is absent. Other exits are lookup failures.
        Ok(out) => out.status.code() != Some(2),
        Err(_) => true,
    }
}

/// Flush for `who` in the repository at `root`, under the write lock for the whole run.
///
/// `liveness` answers for a session id (a sweep reads it), `held` says whether a session holds a
/// publish hold ([`hold_exists`]), and `now` is the clock a sweep measures the quiet hour with.
/// An error means nothing was removed, unless its text names a commit that was made.
pub async fn flush(
    root: &Path,
    who: &Flusher,
    liveness: &dyn Fn(&str) -> Liveness,
    held: &dyn Fn(&str) -> bool,
    now: SystemTime,
) -> Result<FlushReport> {
    let config = crate::config::project::ProjectConfig::load_or_default(root)
        .context("reading the project's write-lock timeout")?;
    let timeout = Duration::from_secs(config.security.write_lock_timeout_secs);
    flush_with(&Git::new(root), root, who, liveness, held, now, timeout).await
}

async fn flush_with(
    git: &Git<'_>,
    root: &Path,
    who: &Flusher,
    liveness: &dyn Fn(&str) -> Liveness,
    held: &dyn Fn(&str) -> bool,
    now: SystemTime,
    timeout: Duration,
) -> Result<FlushReport> {
    let _lock = crate::cli::write_lock::take_at(root, timeout, "box flush").await?;
    flush_locked(git, root, who, liveness, held, now)
}

/// The flush below the lock: the caller holds it.
fn flush_locked(
    git: &Git<'_>,
    root: &Path,
    who: &Flusher,
    liveness: &dyn Fn(&str) -> Liveness,
    held: &dyn Fn(&str) -> bool,
    now: SystemTime,
) -> Result<FlushReport> {
    // A kept outcome whose session file was deleted by hand has nothing left to explain.
    batch::drop_orphan_last(root);
    let set = batch::read_records(root)?;
    // The torn lines are named here, before any removal: a session file left with no record is
    // deleted with its torn lines.
    let mut report = FlushReport {
        torn: set.torn.clone(),
        ..FlushReport::default()
    };
    let all = batch::chains(&set);
    let taken = taken_chains(root, &set, &all, who, liveness, now)?;
    if taken.is_empty() {
        keep_outcome(root, who, &[], &report);
        return Ok(report);
    }
    // Every check below reads this commit, and the commit step must stand on it too.
    let base = head_commit(root)?;

    // Each session's hold and each collection folder's readmes are looked up once.
    let held_once = held_once(held);
    let readme_once = readme_once(root, &base);

    let mut eligible: Vec<&Chain> = Vec::new();
    let mut settled: BTreeSet<String> = BTreeSet::new();
    for chain in taken {
        let path = &chain.path;
        match verdict_of(root, &base, chain, &held_once, &readme_once, batch::blob_of) {
            Verdict::Eligible => eligible.push(chain),
            Verdict::Done => {
                report.done.push(path.clone());
                settled.insert(path.clone());
            }
            Verdict::Stuck(why) => report.stuck.push((path.clone(), why)),
        }
    }
    let guard = BranchGuard::new(root);
    guard.settle_stuck(&mut report.stuck);
    if !eligible.is_empty() {
        let carried = eligible
            .iter()
            .map(|c| carried(root, &base, c))
            .collect::<Result<Vec<Chain>>>()?;
        commit_eligible(
            git,
            &guard,
            who,
            &base,
            &carried.iter().collect::<Vec<_>>(),
            &mut report,
            &mut settled,
        )?;
    }
    keep_outcome(root, who, &eligible, &report);
    if !settled.is_empty() {
        batch::remove_paths(root, &settled).with_context(|| {
            let made = match (&report.sha, &report.stands) {
                (Some(sha), _) => format!("commit {sha} was made, but "),
                (None, Some(note)) => format!("a commit was made ({note}), but "),
                (None, None) => String::new(),
            };
            format!(
                "{made}the records of the committed and done paths could not be removed; a later \
                 flush finds those paths done and drops them"
            )
        })?;
    }
    report.done.sort();
    Ok(report)
}

/// Keep what a flush that did not end clean says (`failed` or `stands`) for each session whose
/// records it touched (the flushing session and the sessions of the `eligible` chains), where the
/// views read it ([`batch::write_last`]); a clean flush forgets it. A flush that did not commit
/// because `HEAD` moved changes nothing: the next flush judges again. Keeping it is best effort: a
/// view that lacks the line is no reason to fail a flush.
fn keep_outcome(root: &Path, who: &Flusher, eligible: &[&Chain], report: &FlushReport) {
    let mut sessions: BTreeSet<&str> = eligible
        .iter()
        .flat_map(|c| c.records.iter().map(|r| r.session.as_str()))
        .collect();
    if let Flusher::Session { id, .. } = who {
        sessions.insert(id);
    }
    // A view has one line for it.
    let first = |reason: &String| reason.lines().next().unwrap_or_default().to_string();
    let outcome = match (&report.failed, &report.stands) {
        (Some(reason), _) if super::guard::is_refusal(reason) => Some(("failed", first(reason))),
        (Some(reason), _) => Some(("failed", reason.clone())),
        (None, Some(reason)) => Some(("stands", reason.clone())),
        (None, None) if report.moved.is_some() => return,
        (None, None) => None,
    };
    for sid in sessions {
        let _ = match &outcome {
            Some((kind, reason)) => batch::write_last(root, sid, kind, reason),
            None => batch::clear_last(root, sid),
        };
    }
}

/// `held`, asked once per session: the lookup runs a git process.
pub(super) fn held_once(held: impl Fn(&str) -> bool) -> impl Fn(&str) -> bool {
    let memo: RefCell<BTreeMap<String, bool>> = RefCell::default();
    move |sid: &str| -> bool {
        if let Some(h) = memo.borrow().get(sid) {
            return *h;
        }
        let h = held(sid);
        memo.borrow_mut().insert(sid.to_string(), h);
        h
    }
}

/// For a batched path, the uncommitted readmes of its collection (and parent box) against `base`,
/// with per-folder lookups memoized across all chains in a flush or view.
pub(super) fn readme_once<'a>(
    root: &'a Path,
    base: &'a str,
) -> impl Fn(&str) -> Result<Vec<String>, String> + 'a {
    let has_memo: RefCell<BTreeMap<String, Result<bool, String>>> = RefCell::default();
    let missing_memo: RefCell<BTreeMap<String, Result<Vec<String>, String>>> = RefCell::default();
    move |path: &str| -> Result<Vec<String>, String> {
        let git = Git::new(root);
        let has_readme = |dir: &str| -> Result<bool, String> {
            if let Some(found) = has_memo.borrow().get(dir) {
                return found.clone();
            }
            let found = if disk_readme(root, dir).is_some() {
                Ok(true)
            } else {
                holds_readme(&git, Some(base), dir).map_err(|e| format!("{e:#}"))
            };
            has_memo.borrow_mut().insert(dir.to_string(), found.clone());
            found
        };
        let Some(dir) = collection_dir_of(path, &has_readme)? else {
            return Ok(Vec::new());
        };
        if let Some(found) = missing_memo.borrow().get(&dir) {
            return found.clone();
        }
        let found = uncommitted_readmes(&git, &dir, Some(base)).map_err(|e| format!("{e:#}"));
        missing_memo.borrow_mut().insert(dir, found.clone());
        found
    }
}

/// Walk `below` (segments under `docs/boxes/`, length >= 2) upward from the deepest folder to
/// `<box>/<coll>` and return the nearest ancestor that holds a readme on disk or in `base`. Falls
/// back to the deepest folder when no ancestor holds a readme.
fn resolve_collection_ancestor(
    below: &[String],
    has_readme: &dyn Fn(&str) -> Result<bool, String>,
) -> Result<Option<String>, String> {
    use crate::librarian::lifecycle::layout::BOXES_DIR;
    for len in (2..=below.len()).rev() {
        let dir = format!("{BOXES_DIR}/{}", below[..len].join("/"));
        if has_readme(&dir)? {
            return Ok(Some(dir));
        }
    }
    Ok(Some(format!("{BOXES_DIR}/{}", below.join("/"))))
}

/// The collection folder of a batched path, when it sits inside one: an entry, a file in a plain
/// subfolder or directly inside a collection folder, or a support file under a collection's
/// `files/`, `.hidden/` or `scripts/` folder. Returns `None` for paths outside `docs/boxes/`, for
/// box-level files (including box readmes and `docs/boxes/<box>/scripts/`), and for a collection
/// readme itself so committing a readme is never blocked by itself.
fn collection_dir_of(
    path: &str,
    has_readme: &dyn Fn(&str) -> Result<bool, String>,
) -> Result<Option<String>, String> {
    use crate::librarian::identity::key::{components, is_folder_index};
    use crate::librarian::lifecycle::layout::{entry_files_of, BOXES_DIR, SCRIPTS_FOLDER};
    let root = components(BOXES_DIR);
    if let Some(e) = entry_files_of(path) {
        let segs = components(&e.collection_dir);
        if segs.len() >= root.len() + 2 && segs[..root.len()] == root[..] {
            return resolve_collection_ancestor(&segs[root.len()..], has_readme);
        }
        return Ok(Some(e.collection_dir));
    }
    let segs = components(path);
    if segs.len() <= root.len() || segs[..root.len()] != root[..] {
        return Ok(None);
    }
    let below = &segs[root.len()..];
    if below.len() < 3 {
        return Ok(None);
    }
    // Check `scripts/` before `is_folder_index` so `docs/boxes/<box>/<coll>/scripts/readme.md` is
    // checked against its collection, while `docs/boxes/scripts/...` and
    // `docs/boxes/<box>/scripts/...` belong to no collection.
    if let Some(i) = below.iter().position(|s| s == SCRIPTS_FOLDER) {
        if i < 2 || i + 1 >= below.len() {
            return Ok(None);
        }
        return resolve_collection_ancestor(&below[..i], has_readme);
    }
    if is_folder_index(path) {
        return Ok(None);
    }
    resolve_collection_ancestor(&below[..below.len() - 1], has_readme)
}

/// What a flush would do with `chain` against the commit `base` and the working file: the one
/// judgment of the flush and of the views. A path that cannot be read is stuck, with a reason that
/// says so. When HEAD is no point of the chain, a stuck reason that sends the caller to the diff also
/// names the path's last commit ([`batch::naming_last_commit`]), because [`batch::judge_away`] is pure and cannot ask git. A new
/// entry (`head == Blob::Absent`) whose collection or box readme is not yet in `base` is stuck
/// with the same refusal line as `commit: new-entries` ([`uncommitted_readme_refusal`]). Edits to
/// entries already in `base` are not blocked by an untracked readme. `work_blob` reads the
/// working file: a flush passes [`batch::blob_of`], which writes the object, so a recorded `post`
/// that gc removed from the store is rewritten from the file (the bytes are the same, which is what
/// the judge just checked); a view and the sweep pre-check pass [`batch::blob_read`] and write
/// nothing.
pub(super) fn verdict_of(
    root: &Path,
    base: &str,
    chain: &Chain,
    held: &dyn Fn(&str) -> bool,
    missing_readme: &dyn Fn(&str) -> Result<Vec<String>, String>,
    work_blob: fn(&Path, &str) -> Result<batch::Blob>,
) -> Verdict {
    let path = &chain.path;
    let away = batch::away_from(root);
    match (batch::head_blob(root, base, path), work_blob(root, path)) {
        (Ok(head), Ok(work)) => match batch::judge_away(chain, &head, &work, held, away) {
            Verdict::Eligible if head == Blob::Absent => match missing_readme(path) {
                Ok(missing) if !missing.is_empty() => {
                    Verdict::Stuck(uncommitted_readme_refusal(root, &missing, &[path]))
                }
                Ok(_) => Verdict::Eligible,
                Err(why) => Verdict::Stuck(format!(
                    "{path} cannot be checked against its collection readme ({why})"
                )),
            },
            Verdict::Eligible => Verdict::Eligible,
            Verdict::Stuck(why) if chain.since(&head).is_none() => {
                Verdict::Stuck(batch::naming_last_commit(why, path, || {
                    batch::last_commit(root, base, path)
                }))
            }
            Verdict::Stuck(why) => Verdict::Stuck(why),
            Verdict::Done => Verdict::Done,
        },
        (Err(e), _) | (_, Err(e)) => Verdict::Stuck(format!(
            "{path} cannot be read ({e:#}); replace or remove {path} to settle it"
        )),
    }
}

/// The chains `who` takes, whole: a session's own (by id or pid), or a sweep's.
fn taken_chains<'c>(
    root: &Path,
    set: &RecordSet,
    all: &'c [Chain],
    who: &Flusher,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
) -> Result<Vec<&'c Chain>> {
    let swept = match who {
        Flusher::Session { .. } => BTreeSet::new(),
        Flusher::DeadSweep => swept_sessions(root, set, liveness, now)?,
    };
    let takes = |r: &BatchRecord| match who {
        Flusher::Session { id, pid } => r.session == *id || (pid.is_some() && r.pid == *pid),
        Flusher::DeadSweep => swept.contains(&r.session),
    };
    Ok(all
        .iter()
        .filter(|c| c.records.iter().any(&takes))
        .collect())
}

/// The sessions a sweep takes: not live, with a session file unchanged for [`SWEEP_QUIET`] at
/// `now`. A file changed after `now` (a clock step) is not quiet. The file's age is read first, so
/// `liveness` (a registry read) is asked only about a session whose file is old enough.
pub(super) fn swept_sessions(
    root: &Path,
    set: &RecordSet,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
) -> Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for sid in set.by_session.keys() {
        // Claude registry liveness cannot establish whether a Codex owner is gone.
        if Session::codex_root(sid).is_some() {
            continue;
        }
        let name = format!("{BATCH_DIR}/{sid}.jsonl");
        let modified = std::fs::metadata(root.join(&name)).and_then(|m| m.modified());
        let quiet = |m: SystemTime| now.duration_since(m).is_ok_and(|age| age >= SWEEP_QUIET);
        if modified.as_ref().is_ok_and(|m| !quiet(*m)) {
            continue;
        }
        if matches!(liveness(sid), Liveness::Live { .. }) {
            continue;
        }
        // Only a session that is not live reports a file it cannot stat.
        let modified =
            modified.with_context(|| format!("cannot read the change time of {name}"))?;
        if quiet(modified) {
            out.insert(sid.clone());
        }
    }
    Ok(out)
}

/// The eligible `chain` with only the records the commit carries ([`Chain::since`]): the message, the
/// co-authors and the remedy of a spent branch must not name a write that `base` already holds. One
/// record is always carried, so git is asked only for a longer chain.
fn carried(root: &Path, base: &str, chain: &Chain) -> Result<Chain> {
    let mut out = chain.clone();
    if chain.records.len() > 1 {
        let head = batch::head_blob(root, base, &chain.path)?;
        if let Some(since) = chain.since(&head) {
            out.records = since.to_vec();
        }
    }
    Ok(out)
}

/// The commit `HEAD` names. A repository with no commit is an error: a flush commits on top of
/// `HEAD`.
pub(super) fn head_commit(root: &Path) -> Result<String> {
    let out = batch::git(root)
        .args(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .output()
        .context("cannot run git rev-parse")?;
    if !out.status.success() {
        return Err(NoCommit.into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// What becomes of the records a refused flush keeps.
const RECORDS_GO: &str =
    "# the next flush drops the records of these files: they stay until the files are gone from here";

/// Commit the `eligible` chains, judged against `base` and cut to what the commit carries
/// ([`carried`]), in one commit on `base`, and record in `report` and `settled` what the commit step
/// did. A path goes into `settled` (its records are removed) only when `HEAD` carries its recorded
/// blob. `guard` refuses on a spent branch: nothing is committed, and the records stay until the
/// remedy took their files away.
fn commit_eligible(
    git: &Git<'_>,
    guard: &BranchGuard<'_>,
    who: &Flusher,
    base: &str,
    eligible: &[&Chain],
    report: &mut FlushReport,
    settled: &mut BTreeSet<String>,
) -> Result<()> {
    if guard.refuses() {
        // A chain that can be committed starts from what `HEAD` holds.
        guard.nothing_held();
        for c in eligible {
            guard.wrote(&[&c.path]);
            for r in c
                .records
                .iter()
                .filter(|_| c.records[0].pre != Blob::Absent)
            {
                guard.again(
                    &c.path,
                    Redo::Same {
                        key: r.box_key.clone(),
                        verb: r.verb.clone(),
                        entry: stem(&c.path),
                    },
                );
            }
        }
        report.failed = guard.refusal().map(|why| format!("{why}\n{RECORDS_GO}"));
        return Ok(());
    }
    report.note = guard.unchecked();
    let staged: Vec<StagedBlob> = eligible
        .iter()
        .filter_map(|c| {
            c.records.last().map(|r| StagedBlob {
                path: c.path.clone(),
                blob: r.post.clone(),
            })
        })
        .collect();
    let (subject, body) = message(eligible);
    let co = co_authors(who, eligible);
    match commit_blobs(git, base, &staged, &subject, &body, &co)? {
        CommitOutcome::Committed { sha, paths } => {
            // `Committed` means the commit sits directly on `base`: the checks stand.
            for c in eligible {
                // A path the commit step left out already matched its base: it is done.
                if paths.contains(&c.path) {
                    report.committed.push(c.path.clone());
                } else {
                    report.done.push(c.path.clone());
                }
                settled.insert(c.path.clone());
            }
            report.sha = Some(sha);
        }
        CommitOutcome::CommitStands { reason, paths } => {
            // `paths` are the ones `HEAD` holds as recorded; the others keep their records.
            for p in paths {
                settled.insert(p.clone());
                report.committed.push(p);
            }
            report.stands = Some(reason);
        }
        // `HEAD` moved before, during or after the commit was built, and nothing is committed:
        // every record stays for the next flush to judge again.
        CommitOutcome::NotCommitted { reason, .. } | CommitOutcome::Failed { reason, .. }
            if head_moved(&reason) =>
        {
            report.moved = Some(reason);
        }
        // Every eligible path differs from `base`, so "nothing to commit" cannot come back here;
        // any other `NotCommitted` is a commit step that did not run, and the records stay.
        CommitOutcome::NotCommitted { reason, .. } | CommitOutcome::Failed { reason, .. } => {
            report.failed = Some(reason)
        }
    }
    let committed: BTreeSet<&str> = report.committed.iter().map(String::as_str).collect();
    report.boxes = eligible
        .iter()
        .filter(|c| committed.contains(c.path.as_str()))
        .filter_map(|c| c.records.last())
        .map(|r| r.box_key.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Ok(())
}

/// The subject and body of the flush commit: `<n> entries in <boxes>`, then one line per path
/// with its box and verbs.
fn message(chains: &[&Chain]) -> (String, String) {
    let boxes: BTreeSet<&str> = chains
        .iter()
        .filter_map(|c| c.records.last())
        .map(|r| r.box_key.as_str())
        .collect();
    let subject = format!(
        "docs(trackers): box flush: {} entries in {}",
        chains.len(),
        boxes.into_iter().collect::<Vec<_>>().join(", ")
    );
    let body = chains
        .iter()
        .map(|c| {
            let mut verbs: Vec<&str> = Vec::new();
            for r in &c.records {
                if !verbs.contains(&r.verb.as_str()) {
                    verbs.push(&r.verb);
                }
            }
            let box_key = c.records.last().map_or("", |r| r.box_key.as_str());
            format!("{} ({box_key} {})", c.path, verbs.join(", "))
        })
        .collect::<Vec<_>>()
        .join("\n");
    (subject, body)
}

/// The `Co-Authored-Session-Id` trailers: every session of the committed chains but the one the
/// repository's hooks name in `Session-Id`.
fn co_authors(who: &Flusher, chains: &[&Chain]) -> Vec<String> {
    let mut sessions: BTreeSet<String> = chains
        .iter()
        .flat_map(|c| c.records.iter().map(|r| r.session.clone()))
        .collect();
    match who {
        // The flushing session is the `Session-Id`.
        Flusher::Session { id, .. } => {
            sessions.remove(id);
        }
        // A sweep runs in a process that is none of the swept sessions: the hooks' `Session-Id`
        // names the caller, so every swept session is a co-author.
        Flusher::DeadSweep => {}
    }
    sessions
        .into_iter()
        .map(|owner| match Session::codex_root(&owner) {
            Some(root) => format!("codex:{root}"),
            None => owner,
        })
        .collect()
}

/// The repository has no commit yet: a refusal of the flush, which commits on top of `HEAD`.
#[derive(Debug)]
pub struct NoCommit;

impl fmt::Display for NoCommit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "HEAD names no commit: the repository has no commit yet, and a flush commits on top \
             of HEAD; make the first commit, then run the flush again",
        )
    }
}

impl std::error::Error for NoCommit {}

// ---- the command line ---------------------------------------------------------------------

/// The usage of `codescout box flush`.
pub const FLUSH_USAGE: &str = concat!(
    "codescout box flush [--project <root>] [--session <id>] [--json]\n",
    "  commit the entries this session wrote in batched boxes in one commit, and the entries of\n",
    "  sessions that are gone in another\n",
    "  the root is CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID (the last with ANTIGRAVITY_AGENT=1); --session may repeat it\n",
    "  flush Codex records from their owning session\n",
    "  --project <root> goes before --session <id>: the words after --session belong to flush\n",
    "  the lines of the sweep of gone sessions start with `sweep: `\n",
    "  the dropped count adds the paths of both runs\n",
    "  exit 0 flush ran (stuck paths are printed, not errors); 1 the commit step failed or a commit stands; 2 NOT DONE\n",
);

/// Whether the call is `codescout box flush`.
pub(super) fn is_flush(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("flush")
}

/// What the words after `flush` ask for.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// The usage, and no flush.
    Help,
    /// A flush, for the id of `--session` when given.
    Flush { session: Option<String> },
}

/// The words after `flush`: `--session <id>` (or `--session=<id>`), `--json` (the call's own, read
/// elsewhere) and a request for help. Anything else is an error text, one line.
pub(super) fn parse_words(words: &[String]) -> Result<Ask, String> {
    let mut session: Option<String> = None;
    let mut help = false;
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let given = match w.as_str() {
            "--json" => continue,
            word if super::is_help_word(word) => {
                help = true;
                continue;
            }
            "--session" => it.next().cloned().unwrap_or_default(),
            _ => match w.strip_prefix("--session=") {
                Some(id) => id.to_string(),
                None if w == "--project" || w.starts_with("--project=") => {
                    return Err(format!(
                        "flush reads {w} only before --session, because the words after \
                         --session belong to flush: put --project before --session"
                    ))
                }
                None => {
                    return Err(format!(
                        "flush takes --session <id>, --json and --help only; {w:?} is none of them"
                    ))
                }
            },
        };
        if given.is_empty() {
            return Err("--session needs a session id".into());
        }
        if session.replace(given).is_some() {
            return Err("--session is given twice".into());
        }
    }
    Ok(if help {
        Ask::Help
    } else {
        Ask::Flush { session }
    })
}

/// The commit hooks attribute the flush to its native root. An explicit flag may
/// repeat that root but cannot stand in for it or select a different owner.
pub(super) fn session_for(flag: Option<&str>, env_id: Option<&str>) -> Result<String, String> {
    let Some(owner) = env_id else {
        let why = "no unambiguous root session from CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID";
        return Err(match flag {
            Some(flag) => {
                format!("flush needs a session id; {why}; --session {flag} cannot stand in for it")
            }
            None => format!("flush needs a session id; {why}; run it inside the owning session"),
        });
    };
    let root = Session::codex_root(owner).unwrap_or(owner);
    if let Some(flag) = flag.filter(|flag| *flag != root) {
        return Err(format!(
            "flush needs a session id; --session {flag} differs from the native root {root}; \
             commit hooks stamp Session-Id from CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID"
        ));
    }
    Ok(owner.to_string())
}

/// The flush of the session `id`, then a sweep of the sessions that are gone. The sweep runs only
/// when the first run returned, and its result never replaces the first one.
async fn run_both(
    root: &Path,
    id: &str,
    pid: Option<i64>,
    liveness: &dyn Fn(&str) -> Liveness,
    held: &dyn Fn(&str) -> bool,
    now: SystemTime,
) -> (Result<FlushReport>, Option<Result<FlushReport>>) {
    let who = Flusher::Session {
        id: id.to_string(),
        pid,
    };
    let own = flush(root, &who, liveness, held, now).await;
    if own.is_err() {
        return (own, None);
    }
    let swept = flush(root, &Flusher::DeadSweep, liveness, held, now).await;
    (own, Some(swept))
}

/// The seven leading characters of a commit id.
fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// The lines one run prints: the commit, what stands, what moved, what failed, the stuck chains.
/// Every line of the sweep run (not the indented paths under its commit line) starts with `sweep: `,
/// so a reader can tell which run committed, moved, failed or left a chain stuck.
pub(super) fn run_lines(r: &FlushReport, swept: bool, lines: &mut Vec<String>) {
    let mark = if swept { "sweep: " } else { "" };
    if !r.committed.is_empty() {
        let id = r.sha.as_deref().map_or("commit id unknown", short);
        lines.push(format!(
            "{mark}committed {} entries in {}: {id}",
            r.committed.len(),
            r.boxes.join(", ")
        ));
        lines.extend(r.committed.iter().map(|p| format!("  {p}")));
    }
    if let Some(stands) = &r.stands {
        lines.push(format!("{mark}stands: {stands}"));
    }
    if let Some(moved) = &r.moved {
        lines.push(format!("{mark}NOT COMMITTED — {moved}"));
    }
    if let Some(failed) = &r.failed {
        lines.push(format!("{mark}failed: {failed}"));
    }
    if let Some(note) = &r.note {
        lines.push(format!("{mark}{note}"));
    }
    lines.extend(
        r.stuck
            .iter()
            .map(|(p, why)| format!("{mark}stuck: {p}: {why}")),
    );
}

/// The text of a flush that ran: the lines of each run, the torn lines of both once, the count of
/// dropped chains, `nothing to commit` when no run had anything, and the sweep's error.
fn render(own: &FlushReport, swept: Option<&FlushReport>, sweep_error: Option<&str>) -> String {
    let mut lines: Vec<String> = Vec::new();
    run_lines(own, false, &mut lines);
    if let Some(s) = swept {
        run_lines(s, true, &mut lines);
    }
    let torn: BTreeSet<&(String, usize)> = own
        .torn
        .iter()
        .chain(swept.iter().flat_map(|s| s.torn.iter()))
        .collect();
    lines.extend(
        torn.into_iter()
            .map(|(file, line)| format!("torn: {file}:{line} skipped")),
    );
    let dropped = own.done.len() + swept.map_or(0, |s| s.done.len());
    if dropped > 0 {
        lines.push(format!(
            "dropped the records of {dropped} paths the working tree already matches"
        ));
    }
    let nothing = |r: &FlushReport| {
        r.committed.is_empty()
            && r.done.is_empty()
            && r.stuck.is_empty()
            && r.stands.is_none()
            && r.moved.is_none()
            && r.failed.is_none()
    };
    if nothing(own) && swept.is_none_or(nothing) {
        lines.push("nothing to commit".into());
    }
    if let Some(e) = sweep_error {
        lines.push(format!("sweep: {e}"));
    }
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// What the command prints and exits with, from the result of the flush and of the sweep, and the
/// reason of a refusal or failure for the usage row. Exit 0: the flush ran (stuck paths and a
/// moved `HEAD` are printed, not errors). Exit 1: the commit step failed, a commit stands and needs
/// a hand, or the flush returned an error. Exit 2: the repository has no commit. The sweep's errors
/// are a `sweep:` line.
pub(super) fn conclude(
    own: Result<FlushReport>,
    swept: Option<Result<FlushReport>>,
    json: bool,
) -> (Outcome, String) {
    let own = match own {
        Ok(r) => r,
        Err(e) => {
            let reason = one_line(&e);
            if e.downcast_ref::<NoCommit>().is_some() {
                return (super::not_done(json, &reason), reason);
            }
            let stdout = if json {
                format!("{}\n", serde_json::json!({"flush": null, "error": reason}))
            } else {
                format!("failed: {reason}\n")
            };
            return (Outcome { code: 1, stdout }, reason);
        }
    };
    let (swept, sweep_error) = match swept {
        Some(Ok(r)) => (Some(r), None),
        Some(Err(e)) => (None, Some(one_line(&e))),
        None => (None, None),
    };
    let stdout = if json {
        format!(
            "{}\n",
            serde_json::json!({"flush": own, "sweep": swept, "sweep_error": sweep_error})
        )
    } else {
        render(&own, swept.as_ref(), sweep_error.as_deref())
    };
    let reason = own
        .failed
        .as_deref()
        .or(own.stands.as_deref())
        .map(|f| f.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let code = i32::from(own.failed.is_some() || own.stands.is_some());
    (Outcome { code, stdout }, reason)
}

/// `codescout box flush` below the project lookup: parse the words, take the session id from
/// `env_id`, flush for it and sweep, and decide the answer ([`conclude`]). A refusal is `NOT DONE`.
pub(super) async fn flush_command(
    root: &Path,
    words: &[String],
    env_id: Option<&str>,
    json: bool,
    liveness: &dyn Fn(&str) -> Liveness,
    held: &dyn Fn(&str) -> bool,
    now: SystemTime,
) -> (Outcome, String) {
    let refuse = |reason: String| (super::not_done(json, &reason), reason);
    let flag = match parse_words(words) {
        Err(e) => return refuse(e),
        Ok(Ask::Help) => {
            let stdout = super::help_stdout(json, FLUSH_USAGE.to_string());
            return (Outcome { code: 0, stdout }, String::new());
        }
        Ok(Ask::Flush { session }) => session,
    };
    let id = match session_for(flag.as_deref(), env_id) {
        Ok(id) => id,
        Err(e) => return refuse(e),
    };
    // The pid of the process that owns the session, when the registry names it: a record written
    // before a `/clear` carries another id and the same pid.
    let pid = match liveness(&id) {
        Liveness::Live { pid } => Some(pid),
        Liveness::Dead | Liveness::Unknown => None,
    };
    let (own, swept) = run_both(root, &id, pid, liveness, held, now).await;
    conclude(own, swept, json)
}

/// Run `codescout box flush`. It is not a session's first box call: no card is printed and no first
/// call is recorded, so the core is never asked. The root is the git root of the call, the
/// registry is the machine's, and a hold is `refs/holds/<id>` of the repository.
pub(super) async fn flush_run(args: &BoxArgs, cwd: &Path, session: &Session) -> Evaluated {
    flush_run_at(args, cwd, session, crate::platform::home_dir()).await
}

/// [`flush_run`] with the home directory whose `.claude*/sessions` folders the registry reads
/// (`None`: no registry, every session is unknown).
async fn flush_run_at(
    args: &BoxArgs,
    cwd: &Path,
    session: &Session,
    home: Option<PathBuf>,
) -> Evaluated {
    let json = super::wants_json(args);
    let root = match super::project_root(args, cwd) {
        Ok(root) => root,
        Err(e) => {
            let reason = one_line(&e);
            return Evaluated {
                outcome: super::not_done(json, &reason),
                root: None,
                reason,
                written_paths: Vec::new(),
            };
        }
    };
    let mut words: Vec<String> = args.verb.iter().chain(args.args.iter()).cloned().collect();
    if args.help {
        words.push("--help".into());
    }
    let liveness = liveness_from(home);
    let held = |sid: &str| hold_exists(&root, sid);
    let (outcome, reason) = flush_command(
        &root,
        &words,
        session.id.as_deref(),
        json,
        &liveness,
        &held,
        SystemTime::now(),
    )
    .await;
    Evaluated {
        outcome,
        root: Some(root),
        reason,
        written_paths: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::commit::tests::{hook, readme_line, repo_with_readme, T};
    use super::*;
    use std::time::UNIX_EPOCH;

    fn repo() -> T {
        repo_with_readme(&readme_line("commit: batched\n"))
    }

    /// A valid record time `n` seconds past a fixed minute.
    fn at(n: u64) -> String {
        batch::record_time(UNIX_EPOCH + Duration::from_secs(1_700_000_000 + n))
    }

    /// One box write as a batched verb makes it: the file is written (`None`: removed) and the
    /// record names the blob before and after.
    #[allow(clippy::too_many_arguments)]
    fn write_as(
        t: &T,
        sid: &str,
        pid: Option<i64>,
        box_key: &str,
        verb: &str,
        rel: &str,
        text: Option<&str>,
        n: u64,
    ) {
        let root = t.repo.path();
        let pre = batch::blob_of(root, rel).unwrap();
        match text {
            Some(s) => t.write(rel, s),
            None => std::fs::remove_file(root.join(rel)).unwrap(),
        }
        let post = batch::blob_of(root, rel).unwrap();
        batch::record_write(
            root,
            &BatchRecord {
                box_key: box_key.into(),
                path: rel.into(),
                verb: verb.into(),
                pre,
                post,
                session: sid.into(),
                pid,
                at: at(n),
            },
        )
        .unwrap();
    }

    /// A write by session `sid` (pid 7) to the box `bugs`.
    fn add(t: &T, sid: &str, rel: &str, text: &str, n: u64) {
        write_as(t, sid, Some(7), "bugs", "new", rel, Some(text), n);
    }

    fn session_file(t: &T, sid: &str) -> std::path::PathBuf {
        t.repo.path().join(BATCH_DIR).join(format!("{sid}.jsonl"))
    }

    fn file_text(t: &T, sid: &str) -> Option<String> {
        std::fs::read_to_string(session_file(t, sid)).ok()
    }

    fn never(_: &str) -> bool {
        false
    }

    fn live(_: &str) -> Liveness {
        Liveness::Live { pid: 1 }
    }

    fn session(id: &str) -> Flusher {
        Flusher::Session {
            id: id.into(),
            pid: None,
        }
    }

    fn run(
        t: &T,
        who: &Flusher,
        liveness: &dyn Fn(&str) -> Liveness,
        now: SystemTime,
    ) -> Result<FlushReport> {
        flush_locked(&t.git(), t.repo.path(), who, liveness, &never, now)
    }

    fn run_session(t: &T, id: &str) -> FlushReport {
        run(t, &session(id), &live, SystemTime::now()).unwrap()
    }

    fn head(t: &T) -> String {
        t.g(&["rev-parse", "HEAD"])
    }

    fn commits(t: &T) -> usize {
        t.g(&["rev-list", "--count", "HEAD"]).parse().unwrap()
    }

    fn message(t: &T, rev: &str) -> String {
        t.g(&["log", "-1", "--format=%B", rev])
    }

    fn show(t: &T, rel: &str) -> String {
        t.g(&["show", &format!("HEAD:{rel}")])
    }

    const A: &str = "docs/boxes/l/l/a.md";
    const B: &str = "docs/boxes/l/l/b.md";
    const OLD: &str = "docs/boxes/l/l/old.md";

    // ---- the commit -----------------------------------------------------------------------

    // mutation: `flush_locked` passes `batch::blob_read` to `verdict_of`; the missing recorded
    // object is then not rewritten, and the commit step fails.
    #[test]
    fn flush_rewrites_a_recorded_object_that_gc_removed_from_the_store() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let post = match batch::blob_of(t.repo.path(), A).unwrap() {
            batch::Blob::Id(id) => id,
            other => panic!("{other:?}"),
        };
        let loose = t
            .repo
            .path()
            .join(".git/objects")
            .join(&post[..2])
            .join(&post[2..]);
        std::fs::remove_file(&loose).expect("the recorded object is a loose object");
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        assert!(
            report.failed.is_none() && report.stuck.is_empty(),
            "{report:?}"
        );
        assert_eq!(show(&t, A), "a");
    }

    // mutation: commit each chain on its own, leave the records after a commit, or stage the file
    // on disk instead of the recorded blob.
    #[test]
    fn flush_of_a_session_commits_its_chains_in_one_commit_and_removes_the_records() {
        let t = repo();
        let before = head(&t);
        add(&t, "s1", A, "a\n", 1);
        write_as(
            &t,
            "s1",
            Some(7),
            "bugs",
            "edit",
            OLD,
            Some("old edited\n"),
            2,
        );
        let report = run_session(&t, "s1");

        assert_eq!(report.committed, vec![A.to_string(), OLD.to_string()]);
        assert_eq!(report.sha.as_deref(), Some(head(&t).as_str()));
        assert_eq!((&report.failed, &report.stands), (&None, &None));
        assert!(
            report.done.is_empty() && report.stuck.is_empty(),
            "{report:?}"
        );
        assert_eq!(
            t.g(&["rev-parse", "HEAD~1"]),
            before,
            "one commit on the base"
        );
        assert_eq!(show(&t, A), "a");
        assert_eq!(show(&t, OLD), "old edited");
        assert_eq!(file_text(&t, "s1"), None, "the session file is gone");
        // The shared index holds the committed blobs: nothing staged, nothing modified.
        assert_eq!(t.g(&["status", "--porcelain", "--", A, OLD]), "");
    }

    // mutation: the flush asks no guard, or a refused flush drops the records, so the entry is
    // committed by no later flush.
    #[test]
    fn flush_refuses_on_a_spent_branch_and_keeps_the_records() {
        let t = repo();
        super::super::guard::tests::spend(t.repo.path());
        let before = head(&t);
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1");
        for who in [session("s1"), Flusher::DeadSweep] {
            let later = SystemTime::now() + SWEEP_QUIET * 2;
            let report = run(&t, &who, &|_| Liveness::Dead, later).unwrap();
            let why = report.failed.clone().unwrap_or_default();
            assert!(why.starts_with("work is spent: "), "{who:?}: {report:?}");
            assert!(report.committed.is_empty(), "{report:?}");
            assert_eq!(head(&t), before);
            assert_eq!(file_text(&t, "s1"), records);
            let (out, _) = conclude(Ok(report), None, false);
            assert_eq!(out.code, 1, "{out:?}");
        }
        t.g(&["checkout", "-q", "dev"]);
        assert_eq!(run_session(&t, "s1").committed, vec![A.to_string()]);
    }

    /// The `git diff` and the hand commit that the one stuck reason of a flush prints.
    #[cfg(unix)]
    fn printed(t: &T) -> (String, String, String) {
        let report = run_session(t, "s1");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        let why = report.stuck[0].1.clone();
        let (_, rest) = why.split_once("read `").expect(&why);
        let (diff, rest) = rest.split_once("`, then commit").expect(&why);
        let (_, commit) = rest.split_once("settle it: ").expect(&why);
        (why.clone(), diff.to_string(), commit.to_string())
    }

    /// What the printed `line` prints, run in a subdirectory of the repository, where a path relative
    /// to the root names nothing. `git diff --no-index` ends with 1 when the files differ.
    #[cfg(unix)]
    fn sh(t: &T, line: &str) -> String {
        let out = std::process::Command::new("sh")
            .args(["-c", line])
            .current_dir(t.repo.path().join("docs"))
            .output()
            .unwrap();
        assert!(
            out.status.success() || (line.contains("--no-index") && out.status.code() == Some(1)),
            "{line}: {out:?}"
        );
        String::from_utf8(out.stdout).unwrap()
    }

    // States in which a write of a peer is in the working file and in no record. The printed commands
    // are run as they stand: the diff shows that write, and the commit settles the path.
    // mutation: diff against the index (empty for a new entry and for a staged edit), against the
    // last record in a gap or off HEAD (hides the write), or against a blob when the file is gone
    // (git fails); or `git add` a file that is gone from the index too (git fails).
    #[cfg(unix)]
    #[test]
    fn the_diff_a_stuck_reason_prints_shows_the_unrecorded_write() {
        let edit = |t: &T, rel: &str, text: Option<&str>, n: u64| {
            write_as(t, "s1", Some(8), "bugs", "edit", rel, text, n);
        };
        // Its name, the path, whether the diff shows the unrecorded write alone (it starts at a
        // recorded blob), what the diff shows, and how to make it.
        type State<'a> = (&'a str, &'a str, bool, &'a str, Box<dyn Fn(&T) + 'a>);
        let states: Vec<State> = vec![
            (
                "a new entry, edited",
                A,
                true,
                "\n+a peer's\n",
                Box::new(|t| {
                    add(t, "s1", A, "recorded\n", 1);
                    t.write(A, "recorded\na peer's\n");
                }),
            ),
            (
                "a new entry with a recorded write after the edit",
                A,
                true,
                "\n+a peer's\n+last\n",
                Box::new(|t| {
                    add(t, "s1", A, "recorded\n", 1);
                    t.write(A, "recorded\na peer's\n");
                    edit(t, A, Some("recorded\na peer's\nlast\n"), 2);
                }),
            ),
            (
                "a committed entry, its edit staged",
                OLD,
                true,
                "\n+a peer's\n",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.write(OLD, "recorded\na peer's\n");
                    t.g(&["add", "--", OLD]);
                }),
            ),
            (
                "a recorded edit, then the file is deleted",
                OLD,
                true,
                "\ndeleted file mode",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    std::fs::remove_file(t.repo.path().join(OLD)).unwrap();
                }),
            ),
            (
                "a recorded edit, then the deletion is staged",
                OLD,
                true,
                "\ndeleted file mode",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.g(&["rm", "-q", "-f", "--", OLD]);
                }),
            ),
            (
                "a gap, then the file is deleted",
                OLD,
                true,
                "\ndeleted file mode",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.write(OLD, "recorded\na peer's\n");
                    edit(t, OLD, Some("last\n"), 2);
                    std::fs::remove_file(t.repo.path().join(OLD)).unwrap();
                }),
            ),
            (
                "a gap, then the deletion is staged",
                OLD,
                true,
                "\ndeleted file mode",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.write(OLD, "recorded\na peer's\n");
                    edit(t, OLD, Some("last\n"), 2);
                    t.g(&["rm", "-q", "-f", "--", OLD]);
                }),
            ),
            (
                "a new entry removed in a record, then made again",
                A,
                true,
                "\n+a peer's\n",
                Box::new(|t| {
                    add(t, "s1", A, "recorded\n", 1);
                    edit(t, A, None, 2);
                    t.write(A, "a peer's\n");
                }),
            ),
            (
                "a peer's untracked file, then a recorded write",
                A,
                false,
                "\n+a peer's\n",
                Box::new(|t| {
                    t.write(A, "a peer's\n");
                    edit(t, A, Some("a peer's\nrecorded\n"), 1);
                }),
            ),
            (
                "a version that a peer committed, then a staged edit",
                OLD,
                false,
                "\n+a peer's\n",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.write(OLD, "committed\n");
                    t.g(&["commit", "-q", "-m", "peer", "--", OLD]);
                    t.write(OLD, "recorded\na peer's\n");
                    t.g(&["add", "--", OLD]);
                }),
            ),
            (
                "a committed entry removed in a record, then made again and staged",
                OLD,
                true,
                "\n+a peer's\n",
                Box::new(|t| {
                    edit(t, OLD, None, 1);
                    t.write(OLD, "a peer's\n");
                    t.g(&["add", "--", OLD]);
                }),
            ),
            (
                "a committed entry whose removal a peer committed",
                OLD,
                false,
                "\n+a peer's\n",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.g(&["rm", "-q", "--cached", "--", OLD]);
                    t.g(&["commit", "-q", "-m", "peer"]);
                    t.write(OLD, "recorded\na peer's\n");
                }),
            ),
            (
                "a peer's untracked file, a recorded write, then a gap",
                A,
                false,
                "\n+a peer's\n",
                Box::new(|t| {
                    t.write(A, "a peer's\n");
                    edit(t, A, Some("a peer's\nrecorded\n"), 1);
                    t.write(A, "a peer's\nrecorded\nmore\n");
                    edit(t, A, Some("a peer's\nrecorded\nmore\nlast\n"), 2);
                }),
            ),
            (
                "a version that a peer committed, then a gap",
                OLD,
                false,
                "\n-committed\n",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.write(OLD, "committed\n");
                    t.g(&["commit", "-q", "-m", "peer", "--", OLD]);
                    t.write(OLD, "recorded\na peer's\n");
                    edit(t, OLD, Some("recorded\na peer's\nlast\n"), 2);
                }),
            ),
            (
                "a version that a peer committed, then an edit of a file the index does not hold",
                OLD,
                false,
                "\n+a peer's\n",
                Box::new(|t| {
                    edit(t, OLD, Some("recorded\n"), 1);
                    t.write(OLD, "committed\n");
                    t.g(&["commit", "-q", "-m", "peer", "--", OLD]);
                    t.g(&["rm", "-q", "--cached", "--", OLD]);
                    t.write(OLD, "recorded\na peer's\n");
                }),
            ),
        ];
        for (state, rel, alone, shows, make) in states {
            let t = repo();
            make(&t);
            let (why, diff, commit) = printed(&t);
            let shown = sh(&t, &diff);
            assert!(shown.contains(shows), "{state}: {diff}: {shown}");
            assert!(
                !alone || !shown.contains("\n+recorded"),
                "{state}: {diff}: {shown}"
            );
            // Only a commit that no record explains is named.
            assert_eq!(
                why.contains("the last commit of"),
                state.contains("a peer committed"),
                "{state}: {why}"
            );
            sh(&t, &commit);
            let report = run_session(&t, "s1");
            assert!(report.stuck.is_empty(), "{state}: {rel}: {report:?}");
            assert_eq!(file_text(&t, "s1"), None, "{state}");
        }
    }

    // mutation: print the restore with a path relative to the root, or without the root for `git`.
    #[cfg(unix)]
    #[test]
    fn the_restore_a_stuck_reason_prints_runs_from_a_subdirectory() {
        let t = repo();
        write_as(
            &t,
            "s1",
            Some(8),
            "bugs",
            "edit",
            OLD,
            Some("recorded\n"),
            1,
        );
        let file = t.repo.path().join(OLD);
        std::fs::remove_file(&file).unwrap();
        let (why, _, _) = printed(&t);
        let (_, rest) = why.split_once("last record (`").expect(&why);
        let (restore, _) = rest.split_once("` restores it)").expect(&why);
        sh(&t, restore);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "recorded\n");
        assert_eq!(run_session(&t, "s1").committed, vec![OLD.to_string()]);
    }

    // mutation: a stuck path is told to be committed by hand on the branch whose commits are refused.
    #[test]
    fn a_stuck_path_on_a_spent_branch_has_no_commit_line() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        t.write(A, "changed by hand\n");
        let report = run_session(&t, "s1");
        assert!(
            report.stuck[0].1.contains(" commit -m "),
            "control: {report:?}"
        );
        assert!(
            !report.stuck[0].1.contains("the last commit of"),
            "HEAD is a point of the chain: {report:?}"
        );
        super::super::guard::tests::spend(t.repo.path());
        let report = run_session(&t, "s1");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        let why = &report.stuck[0].1;
        assert!(
            why.starts_with(&format!(
                "the working file changed after its last record; read `git -C {} diff ",
                super::super::new::quoted_root(t.repo.path())
            )),
            "{why}"
        );
        assert!(why.contains("work is spent: "), "{why}");
        assert!(
            !why.contains(" commit -m ") && !why.contains("commit the path"),
            "{why}"
        );
    }

    // mutation: the guard leaves the hand commit of a stuck reason that sends to the diff first.
    #[test]
    fn a_stuck_path_sent_to_the_diff_on_a_spent_branch_has_no_commit_line() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        // A peer commits another version: HEAD is off the chain, and the reason reads the diff first.
        t.write(A, "a peer's\n");
        t.g(&["add", "--", A]);
        t.g(&["commit", "-q", "-m", "peer", "--", A]);
        // The working file is the session's again, so HEAD alone differs from the records.
        t.write(A, "a\n");
        let report = run_session(&t, "s1");
        assert!(
            report.stuck[0].1.contains(" commit -m "),
            "control: {report:?}"
        );
        super::super::guard::tests::spend(t.repo.path());
        let report = run_session(&t, "s1");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        let why = &report.stuck[0].1;
        assert!(why.starts_with("HEAD holds a version of "), "{why}");
        let diff = format!(
            "read `git -C {} diff ",
            super::super::new::quoted_root(t.repo.path())
        );
        assert!(why.contains(&diff), "{why}");
        assert!(why.contains("work is spent: "), "{why}");
        assert!(
            !why.contains(" commit -m ") && !why.contains("commit the path"),
            "{why}"
        );
    }

    // mutation: a spent check that cannot run stops the flush, or the flush does not say it.
    #[test]
    fn flush_goes_on_and_says_so_when_the_spent_check_cannot_run() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        t.write(
            ".codescout/box/roles.toml",
            "[branch]\ntarget = \"no-such\"\n",
        );
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        let (text, _) = conclude(Ok(report.clone()), None, false);
        assert!(
            text.stdout
                .contains("\nbox: the target branch no-such names no commit here"),
            "{text:?}"
        );
        let (json, _) = conclude(Ok(report), None, true);
        let v: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
        assert!(v["flush"]["note"].is_string(), "{v}");
        // With no target the report has no such key.
        let (json, _) = conclude(Ok(FlushReport::default()), None, true);
        assert!(!json.stdout.contains("note"), "{json:?}");
    }

    // mutation: name only the first box, or leave the subject's box list unsorted.
    #[test]
    fn entries_of_two_batched_boxes_in_one_turn_make_one_commit_whose_subject_names_both() {
        let t = repo();
        t.write(
            "docs/boxes/f/f/readme.md",
            &readme_line("commit: batched\n"),
        );
        t.g(&["add", "docs/boxes/f/f/readme.md"]);
        t.g(&["commit", "-q", "-m", "add f readme"]);
        let before = commits(&t);
        let f = "docs/boxes/f/f/x.md";
        write_as(&t, "s1", Some(7), "frictions", "new", f, Some("x\n"), 1);
        write_as(&t, "s1", Some(7), "bugs", "new", A, Some("a\n"), 2);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed.len(), 2, "{report:?}");
        assert_eq!(commits(&t), before + 1);
        let msg = message(&t, "HEAD");
        assert_eq!(
            msg.lines().next().unwrap(),
            "docs(trackers): box flush: 2 entries in bugs, frictions"
        );
        assert!(msg.contains(&format!("{A} (bugs new)")), "{msg}");
        assert!(msg.contains(&format!("{f} (frictions new)")), "{msg}");
    }

    // mutation: skip `uncommitted_readmes` in `verdict_of`, or drop the batch record when refused.
    #[test]
    fn flush_refuses_an_entry_whose_collection_readme_is_untracked_and_keeps_its_record() {
        let t = repo();
        let readme = "docs/boxes/l/l/readme.md";
        t.g(&["rm", "-q", "--cached", readme]);
        t.g(&["commit", "-q", "-m", "untrack collection readme"]);
        let before = head(&t);
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1");

        let report = run_session(&t, "s1");
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(report.sha, None, "{report:?}");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        assert_eq!(report.stuck[0].0, A);
        let why = &report.stuck[0].1;
        assert!(why.contains(readme), "{why}");
        assert!(why.contains("is not committed; commit it first"), "{why}");
        assert!(
            why.contains(&format!(
                "git -C {root} add -- {readme} {A} && git -C {root} commit",
                root = t.repo.path().display()
            )),
            "{why}"
        );
        assert_eq!(head(&t), before, "nothing is committed");
        assert_eq!(
            t.g(&["ls-tree", "--name-only", "HEAD", A]),
            "",
            "entry is not in HEAD"
        );
        assert_eq!(file_text(&t, "s1"), records, "the pending record stays");

        // Once the readme is committed, the next flush commits the entry and drops the record.
        t.g(&["add", "--", readme]);
        t.g(&[
            "commit",
            "-q",
            "-m",
            "commit collection readme",
            "--",
            readme,
        ]);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, A), "a");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: check only the collection readme, ignoring an untracked parent box readme.
    #[test]
    fn flush_refuses_an_entry_whose_box_readme_is_untracked_and_commits_after_it_lands() {
        let t = repo();
        let box_readme = "docs/boxes/l/readme.md";
        t.write(box_readme, "---\nkind: box\n---\n");
        let before = head(&t);
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1");

        let report = run_session(&t, "s1");
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        assert_eq!(report.stuck[0].0, A);
        assert!(
            report.stuck[0].1.contains(box_readme)
                && report.stuck[0]
                    .1
                    .contains("is not committed; commit it first"),
            "{:?}",
            report.stuck[0]
        );
        assert_eq!(head(&t), before);
        assert_eq!(file_text(&t, "s1"), records);

        t.g(&["add", "--", box_readme]);
        t.g(&["commit", "-q", "-m", "commit box readme", "--", box_readme]);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, A), "a");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: fail the entire flush when one collection's readme is untracked, blocking a
    // sibling collection whose readme is already committed.
    #[test]
    fn multi_collection_flush_commits_committed_collection_and_leaves_untracked_readme_stuck() {
        let t = repo();
        let untracked_readme = "docs/boxes/f/f/readme.md";
        let f_entry = "docs/boxes/f/f/x.md";
        t.write(untracked_readme, &readme_line("commit: batched\n"));
        write_as(&t, "s1", Some(7), "bugs", "new", A, Some("a\n"), 1);
        write_as(
            &t,
            "s1",
            Some(7),
            "frictions",
            "new",
            f_entry,
            Some("x\n"),
            2,
        );

        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        assert_eq!(report.stuck[0].0, f_entry);
        assert!(report.stuck[0].1.contains(untracked_readme), "{report:?}");
        assert_eq!(show(&t, A), "a");
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", f_entry]), "");
        let left = file_text(&t, "s1").expect("untracked collection's record stays");
        assert!(left.contains(f_entry) && !left.contains(A), "{left}");

        let (out, _) = conclude(Ok(report), None, false);
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.contains("committed 1 entries in bugs:"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.contains(&format!(
                "stuck: {f_entry}: {untracked_readme} is not committed"
            )),
            "{}",
            out.stdout
        );

        // Committing the untracked readme unblocks the remaining record on the next flush.
        t.g(&["add", "--", untracked_readme]);
        t.g(&[
            "commit",
            "-q",
            "-m",
            "commit f readme",
            "--",
            untracked_readme,
        ]);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![f_entry.to_string()], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, f_entry), "x");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: check working-tree cleanliness of readme.md instead of presence in HEAD.
    #[test]
    fn flush_commits_normally_when_committed_readme_has_unstaged_local_edits() {
        let t = repo();
        let readme = "docs/boxes/l/l/readme.md";
        t.write(
            readme,
            &format!("{}# local note\n", readme_line("commit: batched\n")),
        );
        add(&t, "s1", A, "a\n", 1);

        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, A), "a");
        assert_eq!(file_text(&t, "s1"), None);
        // The local edits to readme.md are not swept into the flush commit.
        assert_eq!(t.g(&["diff", "--name-only", "--", readme]), readme);
    }

    // mutation: only check `layout::place` and miss attached support files under `files/`,
    // non-markdown files, or collection scripts.
    #[test]
    fn flush_refuses_support_non_markdown_and_script_files_when_collection_readme_is_untracked() {
        let t = repo();
        let readme = "docs/boxes/l/l/readme.md";
        t.g(&["rm", "-q", "--cached", readme]);
        t.g(&["commit", "-q", "-m", "untrack collection readme"]);
        let attached = "docs/boxes/l/l/files/a/note.txt";
        let data = "docs/boxes/l/l/data.json";
        let coll_script = "docs/boxes/l/l/scripts/helper.py";
        let script_readme = "docs/boxes/l/l/scripts/readme.md";
        let box_script = "docs/boxes/l/scripts/helper.py";
        add(&t, "s1", attached, "hi\n", 1);
        add(&t, "s1", data, "{}\n", 2);
        add(&t, "s1", coll_script, "pass\n", 3);
        add(&t, "s1", script_readme, "docs\n", 4);
        add(&t, "s1", box_script, "pass\n", 5);

        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![box_script.to_string()], "{report:?}");
        let stuck_paths: Vec<&str> = report.stuck.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            stuck_paths,
            vec![data, attached, coll_script, script_readme],
            "{report:?}"
        );
        for (_, why) in &report.stuck {
            assert!(why.contains(readme), "{why}");
        }
    }

    // mutation: return the immediate parent instead of walking upward to the nearest ancestor with
    // a readme; files in plain subfolders inside a collection then invent a nonexistent
    // `<subfolder>/readme.md` and stay permanently stuck.
    #[test]
    fn flush_resolves_plain_subfolders_inside_a_collection_to_the_enclosing_collection_readme() {
        let t = repo();
        let readme = "docs/boxes/l/l/readme.md";
        let out_json = "docs/boxes/l/l/out/data.json";
        let sub_md = "docs/boxes/l/l/sub/x.md";

        // When the enclosing collection readme IS committed, both flush cleanly.
        add(&t, "s1", out_json, "{}\n", 1);
        add(&t, "s1", sub_md, "x\n", 2);
        let report = run_session(&t, "s1");
        assert_eq!(
            report.committed,
            vec![out_json.to_string(), sub_md.to_string()],
            "{report:?}"
        );
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, out_json), "{}");
        assert_eq!(show(&t, sub_md), "x");

        // When the enclosing collection readme is untracked, new files in plain subfolders report
        // the enclosing collection readme, never a nonexistent `<subfolder>/readme.md`.
        t.g(&["rm", "-q", "--cached", readme]);
        t.g(&["commit", "-q", "-m", "untrack collection readme"]);
        let out_json2 = "docs/boxes/l/l/out/data2.json";
        let sub_md2 = "docs/boxes/l/l/sub/y.md";
        add(&t, "s1", out_json2, "{}\n", 3);
        add(&t, "s1", sub_md2, "y\n", 4);
        let report = run_session(&t, "s1");
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(report.stuck.len(), 2, "{report:?}");
        for (path, why) in &report.stuck {
            assert!(why.contains(readme), "{path}: {why}");
            assert!(
                !why.contains("out/readme.md") && !why.contains("sub/readme.md"),
                "{path}: {why}"
            );
        }
    }

    // mutation: keep only the first missing readme, so the printed command leaves the box readme
    // uncommitted.
    #[test]
    fn flush_names_both_untracked_box_and_collection_readmes_in_one_commit_command() {
        let t = repo();
        let coll_readme = "docs/boxes/l/l/readme.md";
        let box_readme = "docs/boxes/l/readme.md";
        t.g(&["rm", "-q", "--cached", coll_readme]);
        t.g(&["commit", "-q", "-m", "untrack collection readme"]);
        t.write(box_readme, "---\nkind: box\n---\n");
        add(&t, "s1", A, "a\n", 1);

        let report = run_session(&t, "s1");
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        let why = &report.stuck[0].1;
        assert!(
            why.contains(&format!("{box_readme}, {coll_readme} are not committed")),
            "{why}"
        );
        let cmd = why
            .split_once("with their entries: ")
            .map(|(_, c)| c)
            .unwrap_or_else(|| panic!("expected command in: {why}"));
        assert!(
            cmd.contains(&format!("{box_readme} {coll_readme} {A}")),
            "{cmd}"
        );

        // Running the exact printed command commits both readmes and the entry cleanly.
        #[cfg(unix)]
        {
            let mut sh = std::process::Command::new("sh");
            sh.args(["-c", cmd])
                .current_dir(t.repo.path())
                .env("HOME", t.home.path())
                .env("XDG_CONFIG_HOME", t.home.path())
                .env("GIT_CONFIG_NOSYSTEM", "1");
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                sh.env_remove(var);
            }
            let out = sh.output().unwrap();
            assert!(
                out.status.success(),
                "printed command failed: {cmd}\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                t.g(&["ls-tree", "--name-only", "HEAD", box_readme]),
                box_readme
            );
            assert_eq!(
                t.g(&["ls-tree", "--name-only", "HEAD", coll_readme]),
                coll_readme
            );
            assert_eq!(show(&t, A), "a");

            // Next flush sees the entry already in HEAD and drops its record cleanly.
            let again = run_session(&t, "s1");
            assert_eq!(again.done, vec![A.to_string()], "{again:?}");
            assert!(again.stuck.is_empty(), "{again:?}");
            assert_eq!(file_text(&t, "s1"), None);
        }
    }

    // mutation: hardcode lowercase `readme.md` in `uncommitted_readmes`, blocking a collection
    // whose committed readme is uppercase `README.md`.
    #[test]
    fn flush_recognizes_committed_uppercase_readme_and_names_untracked_uppercase_readme() {
        let t = repo();
        let lower = "docs/boxes/l/l/readme.md";
        let upper = "docs/boxes/l/l/README.md";
        t.g(&["rm", "-q", lower]);
        t.write(upper, &readme_line("commit: batched\n"));
        t.g(&["commit", "-q", "-m", "remove lowercase readme"]);
        add(&t, "s1", A, "a\n", 1);

        let report = run_session(&t, "s1");
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        assert!(
            report.stuck[0].1.contains(upper)
                && report.stuck[0].1.contains(&format!(
                    "git -C {root} add -- {upper} {A} && git -C {root} commit",
                    root = t.repo.path().display()
                )),
            "{:?}",
            report.stuck[0]
        );

        t.g(&["add", "--", upper]);
        t.g(&["commit", "-q", "-m", "commit uppercase readme", "--", upper]);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, A), "a");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: run `uncommitted_readmes` on edits to entries already in HEAD, blocking them when
    // a peer creates an untracked box readme draft.
    #[test]
    fn flush_commits_edits_to_a_tracked_entry_even_when_a_peer_adds_an_untracked_box_readme() {
        let t = repo();
        t.write("docs/boxes/l/readme.md", "---\nkind: box\n---\n");
        write_as(&t, "s1", Some(7), "bugs", "edit", OLD, Some("old v2\n"), 1);

        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![OLD.to_string()], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, OLD), "old v2");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: remove the records when the commit step fails.
    #[test]
    fn head_moving_during_flush_prevents_publication_and_keeps_every_record() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        t.write("peer.txt", "peer\n");
        let fired = std::cell::Cell::new(false);
        let peer = |first: &str| {
            if first == "update-ref" && !fired.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
        };
        let git = t.git().with_before(&peer);
        let report = flush_locked(
            &git,
            t.repo.path(),
            &session("s1"),
            &live,
            &never,
            SystemTime::now(),
        )
        .unwrap();
        assert!(fired.get(), "the peer committed");
        // The peer moves HEAD right as the guarded ref update starts.
        let moved = report.moved.clone().expect("HEAD moved is reported");
        assert!(
            moved.contains("nothing was committed"),
            "expected a refusal from the guarded ref update: {moved}"
        );
        assert_eq!(report.failed, None, "HEAD moving is not a failure");
        assert_eq!(report.sha, None);
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(
            message(&t, "HEAD"),
            "peer",
            "the peer commit stays at the tip"
        );
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
    }

    // mutation: map only the judged-base mismatch to `moved`, and leave the pre-check a failure.
    #[test]
    fn head_moving_before_git_commit_starts_reports_moved_and_keeps_every_record() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        t.write("peer.txt", "peer\n");
        let fired = std::cell::Cell::new(false);
        // `write-tree` runs after the base check of `commit_blobs` and before its pre-check.
        let peer = |first: &str| {
            if first == "write-tree" && !fired.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
        };
        let git = t.git().with_before(&peer);
        let report = flush_locked(
            &git,
            t.repo.path(),
            &session("s1"),
            &live,
            &never,
            SystemTime::now(),
        )
        .unwrap();
        assert!(fired.get(), "the peer committed");
        // Window 2: the move is caught by the pre-check, which says the commit never started.
        let moved = report.moved.clone().expect("HEAD moved is reported");
        assert!(
            moved.starts_with("HEAD moved during the commit (it was "),
            "the pre-check caught it: {moved}"
        );
        assert_eq!(report.failed, None, "HEAD moving is not a failure");
        assert_eq!(report.sha, None);
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(message(&t, "HEAD"), "peer");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
    }

    // mutation: match records by session id only.
    #[test]
    fn flush_takes_records_of_another_id_with_the_same_pid() {
        let t = repo();
        write_as(
            &t,
            "before-clear",
            Some(4242),
            "bugs",
            "new",
            A,
            Some("a\n"),
            1,
        );
        write_as(&t, "other", Some(9), "bugs", "new", B, Some("b\n"), 2);
        let who = Flusher::Session {
            id: "after-clear".into(),
            pid: Some(4242),
        };
        let report = run(&t, &who, &live, SystemTime::now()).unwrap();
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(file_text(&t, "before-clear"), None);
        assert!(file_text(&t, "other").is_some(), "another pid is not taken");
        let msg = message(&t, "HEAD");
        assert!(
            msg.contains("Co-Authored-Session-Id: before-clear"),
            "the old id is named: {msg}"
        );
        assert!(!msg.contains("after-clear"), "{msg}");
    }

    // mutation: drop the age check, or measure it the wrong way round.
    #[test]
    fn dead_sweep_skips_a_record_file_younger_than_an_hour() {
        let t = repo();
        add(&t, "gone", A, "a\n", 1);
        let records = file_text(&t, "gone").unwrap();
        let before = head(&t);
        let dead = |_: &str| Liveness::Dead;
        let report = run(&t, &Flusher::DeadSweep, &dead, SystemTime::now()).unwrap();
        assert_eq!(report, FlushReport::default());
        assert_eq!(head(&t), before);
        assert_eq!(file_text(&t, "gone").as_deref(), Some(records.as_str()));

        // The same file an hour and a minute later is swept.
        let later = SystemTime::now() + SWEEP_QUIET + Duration::from_secs(60);
        let report = run(&t, &Flusher::DeadSweep, &dead, later).unwrap();
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(file_text(&t, "gone"), None);
        let msg = message(&t, "HEAD");
        assert!(msg.contains("Co-Authored-Session-Id: gone"), "{msg}");
    }

    // mutation: sweep only `Dead`, or sweep `Live` too.
    #[test]
    fn dead_sweep_counts_unknown_as_dead_after_an_hour() {
        let t = repo();
        add(&t, "unknown", A, "a\n", 1);
        add(&t, "running", B, "b\n", 2);
        let later = SystemTime::now() + SWEEP_QUIET + Duration::from_secs(60);
        let liveness = |sid: &str| match sid {
            "running" => Liveness::Live { pid: 9 },
            _ => Liveness::Unknown,
        };
        let report = run(&t, &Flusher::DeadSweep, &liveness, later).unwrap();
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(file_text(&t, "unknown"), None);
        assert!(
            file_text(&t, "running").is_some(),
            "a live session is not swept"
        );
    }

    #[test]
    fn an_old_codex_batch_waits_for_its_own_flush() {
        let t = repo();
        add(&t, "_codex-root", A, "codex\n", 1);
        let later = SystemTime::now() + SWEEP_QUIET + Duration::from_secs(60);
        let liveness = |_: &str| Liveness::Unknown;
        let report = run(&t, &Flusher::DeadSweep, &liveness, later).unwrap();
        assert!(report.committed.is_empty());
        assert!(file_text(&t, "_codex-root").is_some());

        let report = run_session(&t, "_codex-root");
        assert_eq!(report.committed, vec![A.to_string()]);
        assert!(file_text(&t, "_codex-root").is_none());
    }

    // mutation: skip the hold check for the session's own flush (the sweep keeps its own check).
    // The hold is a real `refs/holds/<sid>` ref, read through `hold_exists`.
    #[test]
    fn a_session_flush_commits_nothing_while_the_session_holds_a_publish_hold() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        t.g(&["update-ref", "refs/holds/s1", "HEAD"]);
        let before = head(&t);
        let held = |sid: &str| hold_exists(t.repo.path(), sid);
        let flush_s1 = || {
            flush_locked(
                &t.git(),
                t.repo.path(),
                &session("s1"),
                &live,
                &held,
                SystemTime::now(),
            )
            .unwrap()
        };
        let report = flush_s1();
        assert_eq!((report.sha.as_deref(), report.committed.len()), (None, 0));
        assert_eq!(head(&t), before, "nothing is committed");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));

        // The hold gone, the same call commits the chain.
        t.g(&["update-ref", "-d", "refs/holds/s1"]);
        let report = flush_s1();
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: commit the chain once per session file, or leave the other session's records.
    #[test]
    fn a_chain_held_in_two_session_files_is_committed_once_with_a_co_author_and_leaves_neither_file(
    ) {
        let t = repo();
        let before = commits(&t);
        add(&t, "s1", A, "a\n", 1);
        write_as(&t, "s2", Some(8), "bugs", "edit", A, Some("a by s2\n"), 2);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(commits(&t), before + 1);
        assert_eq!(show(&t, A), "a by s2");
        let msg = message(&t, "HEAD");
        assert!(msg.contains("Co-Authored-Session-Id: s2"), "{msg}");
        assert!(!msg.contains("Co-Authored-Session-Id: s1"), "{msg}");
        assert!(msg.contains(&format!("{A} (bugs new, edit)")), "{msg}");
        assert_eq!((file_text(&t, "s1"), file_text(&t, "s2")), (None, None));
    }

    // mutation: cap the body, or commit in several batches.
    #[test]
    fn three_hundred_records_make_one_commit_whose_body_lists_every_path() {
        let t = repo();
        let before = commits(&t);
        let paths: Vec<String> = (0..300)
            .map(|i| format!("docs/boxes/l/l/e{i:03}.md"))
            .collect();
        for (i, p) in paths.iter().enumerate() {
            add(&t, "s1", p, &format!("{i}\n"), i as u64);
        }
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, paths);
        assert_eq!(commits(&t), before + 1);
        let msg = message(&t, "HEAD");
        assert_eq!(
            msg.lines().next().unwrap(),
            "docs(trackers): box flush: 300 entries in bugs"
        );
        for p in &paths {
            assert!(msg.contains(&format!("\n{p} (bugs new)\n")), "{p}");
        }
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: commit a done chain, or keep its records.
    #[test]
    fn a_done_chain_loses_its_records_and_makes_no_commit() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        t.g(&["add", A]);
        t.g(&["commit", "-q", "-m", "by hand", "--", A]);
        let before = head(&t);
        let report = run_session(&t, "s1");
        assert_eq!(report.done, vec![A.to_string()]);
        assert_eq!(report.sha, None);
        assert!(
            report.committed.is_empty() && report.failed.is_none(),
            "{report:?}"
        );
        assert_eq!(head(&t), before, "no commit");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: remove a stuck chain's records, or skip the eligible chain beside it.
    #[test]
    fn a_stuck_chain_keeps_its_records_and_is_reported() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        add(&t, "s1", B, "b\n", 2);
        t.write(A, "an edit no record covers\n");
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![B.to_string()]);
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        assert_eq!(report.stuck[0].0, A);
        assert!(
            report.stuck[0].1.contains("working file changed"),
            "{report:?}"
        );
        assert!(report.stuck[0].1.contains("by hand"), "{report:?}");
        assert_eq!(
            t.g(&["ls-tree", "--name-only", "HEAD", A]),
            "",
            "A is not committed"
        );
        let left = file_text(&t, "s1").unwrap();
        assert_eq!(left.lines().count(), 1, "{left}");
        assert!(left.contains(A) && !left.contains(B), "{left}");
    }

    // ---- outcomes of the commit step ---------------------------------------------------------

    // mutation: treat every NotCommitted as a failure that keeps the records.
    // mutation: drop the records when the commit step reports HEAD moved, or report it as a failure.
    #[test]
    fn a_commit_whose_every_chain_is_already_in_head_drops_the_records_and_makes_no_commit() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        // A peer commits the same bytes after the checks, as the commit step starts.
        let fired = std::cell::Cell::new(false);
        let peer = |first: &str| {
            if first == "rev-parse" && !fired.replace(true) {
                t.g(&["add", A]);
                t.g(&["commit", "-q", "-m", "peer", "--", A]);
            }
        };
        let git = t.git().with_before(&peer);
        let report = flush_locked(
            &git,
            t.repo.path(),
            &session("s1"),
            &live,
            &never,
            SystemTime::now(),
        )
        .unwrap();
        assert!(fired.get(), "the peer committed");
        // The commit step refuses a HEAD it was not judged against; every record stays.
        let moved = report.moved.clone().expect("HEAD moved is reported");
        assert!(head_moved(&moved), "{moved}");
        assert_eq!((&report.sha, &report.failed), (&None, &None));
        assert!(
            report.committed.is_empty() && report.done.is_empty(),
            "{report:?}"
        );
        assert_eq!(message(&t, "HEAD"), "peer");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));

        // The next flush judges the chain against the peer's commit: done, no commit.
        let report = run_session(&t, "s1");
        assert_eq!(report.done, vec![A.to_string()]);
        assert_eq!(
            (report.sha, report.failed, report.moved),
            (None, None, None)
        );
        assert_eq!(message(&t, "HEAD"), "peer");
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: read a missing HEAD as an empty tree, or remove the records first.
    #[test]
    fn a_repository_with_no_commit_is_an_error_and_keeps_the_records() {
        let t = T {
            repo: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
        };
        t.g(&["init", "-q", "-b", "main"]);
        // With nothing to take, the flush does not look at git.
        assert_eq!(run_session(&t, "s1"), FlushReport::default());
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        let err = run(&t, &session("s1"), &live, SystemTime::now()).unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("no commit"), "{text}");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
    }

    // mutation: drop the torn list, or stop at the torn line.
    #[test]
    fn the_torn_list_is_reported_and_the_good_records_are_flushed() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let file = session_file(&t, "s1");
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("{\"box\": \"bugs\", \"path\"\n");
        std::fs::write(&file, text).unwrap();
        let report = run_session(&t, "s1");
        assert_eq!(report.torn, vec![("s1.jsonl".to_string(), 2)]);
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(file_text(&t, "s1"), None);
    }

    // mutation: do not keep the outcome, keep it on a clean flush, or read `.last` as a record file.
    #[cfg(unix)]
    #[test]
    fn a_failed_flush_leaves_its_reason_for_the_views_and_a_clean_flush_removes_it() {
        use crate::cli::boxes::pending;
        use std::os::unix::fs::PermissionsExt;
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        // A second path that stays stuck, so the session file outlives the clean flush below and
        // only the flush itself can remove the kept outcome.
        add(&t, "s1", B, "b\n", 2);
        t.write(B, "b edited after its record\n");
        let hook = t.repo.path().join(".git/hooks/pre-commit");
        std::fs::write(&hook, "#!/bin/sh\necho no commits today\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let report = run_session(&t, "s1");
        assert!(report.failed.is_some(), "{report:?}");
        let last = t.repo.path().join(BATCH_DIR).join("s1.last");
        assert!(last.is_file(), "the outcome is kept beside the records");
        // The kept outcome is no record file.
        let set = batch::read_records(t.repo.path()).unwrap();
        assert_eq!(set.by_session.keys().collect::<Vec<_>>(), ["s1"]);
        assert!(set.torn.is_empty(), "{:?}", set.torn);
        // The views say it next to the session's `pending:` line.
        let view = pending::read(t.repo.path());
        let text = view.root_text();
        let (p, f) = (
            text.find("pending: 2 records of session s1").unwrap(),
            text.find("flush failed: failed: ").expect(&text),
        );
        assert!(p < f && text.contains("no commits today"), "{text}");
        let mut json = serde_json::json!({});
        view.root_json(&mut json);
        assert!(
            json["pending"][0]["flush_failed"]
                .as_str()
                .is_some_and(|s| s.contains("no commits today")),
            "{json}"
        );
        // A later clean flush commits, removes the records and the kept outcome.
        std::fs::remove_file(&hook).unwrap();
        let report = run_session(&t, "s1");
        assert!(
            report.failed.is_none() && report.sha.is_some(),
            "{report:?}"
        );
        assert!(
            t.repo.path().join(BATCH_DIR).join("s1.jsonl").exists(),
            "the stuck path keeps the session file"
        );
        assert!(!last.exists(), "a clean flush removes the kept outcome");
        assert!(!pending::read(t.repo.path())
            .root_text()
            .contains("flush failed"));
    }

    // mutation: remove the records whatever the commit step said.
    #[cfg(unix)]
    #[test]
    fn commit_failed_keeps_every_record() {
        use std::os::unix::fs::PermissionsExt;
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        add(&t, "s2", B, "b\n", 2);
        write_as(&t, "s2", Some(8), "bugs", "edit", A, Some("a2\n"), 3);
        let (one, two) = (file_text(&t, "s1").unwrap(), file_text(&t, "s2").unwrap());
        let hook = t.repo.path().join(".git/hooks/pre-commit");
        std::fs::write(&hook, "#!/bin/sh\necho no commits today\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let before = head(&t);
        let report = run_session(&t, "s1");
        let why = report.failed.clone().expect("the commit step failed");
        assert!(why.contains("no commits today"), "{why}");
        assert_eq!((report.sha.as_deref(), report.committed.len()), (None, 0));
        assert_eq!(head(&t), before);
        assert_eq!(file_text(&t, "s1").as_deref(), Some(one.as_str()));
        assert_eq!(file_text(&t, "s2").as_deref(), Some(two.as_str()));
    }

    // mutation: check the base inside the commit step only.
    // mutation: hand commit_blobs the HEAD of the moment instead of the judged base.
    #[test]
    fn head_moving_between_the_check_and_the_commit_keeps_every_record() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        t.write("peer.txt", "peer\n");
        let fired = std::cell::Cell::new(false);
        // The hold lookup runs during the checks, after the base is read.
        let held = |_: &str| {
            if !fired.replace(true) {
                t.g(&["add", "peer.txt"]);
                t.g(&["commit", "-q", "-m", "peer", "--", "peer.txt"]);
            }
            false
        };
        let report = flush_locked(
            &t.git(),
            t.repo.path(),
            &session("s1"),
            &live,
            &held,
            SystemTime::now(),
        )
        .unwrap();
        assert!(fired.get());
        let moved = report.moved.clone().expect("nothing is committed");
        // Window 1: the judged-base check of `commit_blobs`.
        assert!(
            moved.starts_with("HEAD moved after the chains were judged"),
            "{moved}"
        );
        assert!(head_moved(&moved), "{moved}");
        assert_eq!(report.failed, None, "HEAD moving is not a failure");
        assert_eq!(message(&t, "HEAD"), "peer");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
    }

    // mutation: hand commit_blobs the HEAD of the moment instead of the judged base (the peer's
    // version of the path is then overwritten).
    #[test]
    fn a_peer_commit_of_a_flushed_path_before_the_commit_step_commits_nothing_and_keeps_the_records(
    ) {
        let t = repo();
        write_as(&t, "s1", Some(7), "bugs", "edit", OLD, Some("ours\n"), 1);
        let records = file_text(&t, "s1").unwrap();
        let fired = std::cell::Cell::new(false);
        // A peer commits another version of the path after the checks, as the commit step starts.
        let peer = |first: &str| {
            if first == "rev-parse" && !fired.replace(true) {
                let src = t.home.path().join("peer-version");
                std::fs::write(&src, "peer\n").unwrap();
                let id = t.g(&["hash-object", "-w", src.to_str().unwrap()]);
                let tree_entry = format!("100644,{id},{OLD}");
                t.g(&["update-index", "--cacheinfo", &tree_entry]);
                t.g(&["commit", "-q", "-m", "peer"]);
            }
        };
        let git = t.git().with_before(&peer);
        let report = flush_locked(
            &git,
            t.repo.path(),
            &session("s1"),
            &live,
            &never,
            SystemTime::now(),
        )
        .unwrap();
        assert!(fired.get());
        assert!(report.moved.is_some(), "{report:?}");
        assert_eq!((&report.sha, &report.stands), (&None, &None));
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(message(&t, "HEAD"), "peer");
        assert_eq!(show(&t, OLD), "peer", "the peer's version is intact");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));

        // The next flush judges the chain against the peer's commit: HEAD changed, so it is stuck.
        let report = run_session(&t, "s1");
        assert_eq!(report.stuck.len(), 1, "{report:?}");
        assert_eq!(report.stuck[0].0, OLD);
        assert!(
            report.stuck[0].1.contains("HEAD holds a version"),
            "{report:?}"
        );
        // It names the commit that put the version there, before the diff to read: here the peer's.
        let why = &report.stuck[0].1;
        let at = why
            .find(&format!("the last commit of {OLD} is "))
            .unwrap_or_else(|| panic!("{why}"));
        assert!(why[at..].contains(" peer; read `git -C "), "{why}");
        assert_eq!(show(&t, OLD), "peer");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
    }

    /// A hand commit of the working file `rel`, which leaves the records as they are.
    fn hand_commit(t: &T, rel: &str, subject: &str) {
        t.g(&["add", "--", rel]);
        t.g(&["commit", "-q", "-m", subject, "--", rel]);
    }

    /// The records of a session that is gone (`old`) and of `s1`, with a hand commit after each:
    /// `old` wrote `v1`, a scrub made `v2` with no record, `s1` wrote `v3`. HEAD holds `v3`.
    fn records_left_by_hand_commits(t: &T) {
        write_as(t, "old", None, "bugs", "now", OLD, Some("v1\n"), 1);
        hand_commit(t, OLD, "by hand");
        t.write(OLD, "v2\n");
        hand_commit(t, OLD, "scrub");
        write_as(t, "s1", Some(7), "bugs", "edit", OLD, Some("v3\n"), 2);
        hand_commit(t, OLD, "by hand again");
    }

    // The two shapes the friction reports: a hand commit leaves the records of an older session,
    // and HEAD holds the last of them, or a later version that no record names. `judge` took both
    // before `Chain::since`; this pins them through a whole flush.
    // docs/boxes/quality/frictions/2026-12-18-box-flush-leaves-stuck-an-entry-whose-head-version-came-from.md
    #[test]
    fn records_an_older_session_left_after_a_hand_commit_do_not_keep_a_later_write_stuck() {
        for scrub in [false, true] {
            let t = repo();
            write_as(&t, "old", None, "bugs", "now", OLD, Some("v1\n"), 1);
            hand_commit(&t, OLD, "by hand");
            if scrub {
                t.write(OLD, "v2\n");
                hand_commit(&t, OLD, "scrub");
            }
            write_as(&t, "s1", Some(7), "bugs", "close", OLD, Some("v3\n"), 2);
            let report = run_session(&t, "s1");
            assert_eq!(report.committed, [OLD], "scrub {scrub}: {report:?}");
            assert_eq!(show(&t, OLD), "v3");
        }
    }

    // mutation: `judge` looks for a gap in the records before the point HEAD holds.
    #[test]
    fn a_gap_that_is_already_in_head_does_not_keep_a_later_write_stuck() {
        let t = repo();
        records_left_by_hand_commits(&t);
        write_as(&t, "s1", Some(7), "bugs", "close", OLD, Some("v4\n"), 3);
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, [OLD], "{report:?}");
        assert!(report.stuck.is_empty(), "{report:?}");
        assert_eq!(show(&t, OLD), "v4");
        assert_eq!(file_text(&t, "s1"), None);
        assert_eq!(file_text(&t, "old"), None);
        // The commit names the write it carries, not the ones an earlier commit took.
        let msg = message(&t, "HEAD");
        assert!(msg.contains(&format!("{OLD} (bugs close)")), "{msg}");
        assert!(!msg.contains("Co-Authored-Session-Id"), "{msg}");
    }

    // mutation: the remedy reads the first record of the chain, or runs the verbs of the writes HEAD
    // holds again.
    #[test]
    fn a_spent_branch_runs_only_the_writes_after_head_again() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        hand_commit(&t, A, "by hand");
        write_as(&t, "s1", Some(7), "bugs", "close", A, Some("b\n"), 2);
        super::super::guard::tests::spend(t.repo.path());
        let why = run_session(&t, "s1").failed.unwrap_or_default();
        assert!(why.contains("the same `close`"), "{why}");
        assert!(!why.contains("the same `new`"), "{why}");
    }

    // mutation: `judge` drops the check of the links after the point HEAD holds, the check that HEAD
    // is a point of the chain, or the check of the working file.
    #[test]
    fn an_edit_of_a_peer_that_no_record_names_is_never_committed() {
        let close = |t: &T, text: &str, n: u64| {
            write_as(t, "s1", Some(7), "bugs", "close", OLD, Some(text), n)
        };
        let peer_edit = |t: &T| t.write(OLD, "peer\n");
        type Case<'a> = (&'a str, &'a dyn Fn(&T));
        let cases: [Case<'_>; 4] = [
            ("before the first write", &|t| {
                peer_edit(t);
                close(t, "peer\nv4\n", 3);
            }),
            ("between two writes", &|t| {
                close(t, "v4\n", 3);
                peer_edit(t);
                close(t, "peer\nv5\n", 4);
            }),
            ("after the last write", &|t| {
                close(t, "v4\n", 3);
                peer_edit(t);
            }),
            ("committed, and not in the working file", &|t| {
                peer_edit(t);
                hand_commit(t, OLD, "peer");
                t.write(OLD, "v3\n");
                close(t, "v4\n", 3);
            }),
        ];
        for (when, act) in cases {
            // With the older records in the chain, and with the writes of `s1` alone.
            for older in [true, false] {
                let t = repo();
                if older {
                    records_left_by_hand_commits(&t);
                } else {
                    t.write(OLD, "v3\n");
                    hand_commit(&t, OLD, "by hand");
                }
                act(&t);
                let before = (head(&t), file_text(&t, "s1"));
                let report = run_session(&t, "s1");
                assert_eq!(report.stuck.len(), 1, "{when}, {older}: {report:?}");
                assert!(report.committed.is_empty(), "{when}, {older}: {report:?}");
                assert_eq!((head(&t), file_text(&t, "s1")), before, "{when}, {older}");
            }
        }
    }

    // mutation: settle every eligible chain when the commit stands.
    #[test]
    fn a_commit_that_stands_removes_only_the_records_of_the_paths_head_holds_as_recorded() {
        let t = repo();
        // The hook removes the run trailer. The published commit still stands.
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        add(&t, "s1", A, "a\n", 1);
        add(&t, "s1", B, "b\n", 2);
        let fired = std::cell::Cell::new(false);
        // Immediately after publication, a peer commits another version of B.
        let peer = |first: &str| {
            if first == "published" && !fired.replace(true) {
                t.write(B, "peer b\n");
                t.g(&["add", B]);
                t.g(&["commit", "-q", "-m", "peer", "--", B]);
            }
        };
        let git = t.git().with_before(&peer);
        let report = flush_locked(
            &git,
            t.repo.path(),
            &session("s1"),
            &live,
            &never,
            SystemTime::now(),
        )
        .unwrap();
        assert!(fired.get());
        let note = report.stands.clone().expect("the commit stands");
        assert!(note.contains("removed the box run trailer"), "{note}");
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(show(&t, A), "a");
        assert_eq!(show(&t, B), "peer b");
        let left = file_text(&t, "s1").expect("B's record stays");
        assert_eq!(left.lines().count(), 1, "{left}");
        assert!(left.contains(B) && !left.contains(A), "{left}");
    }

    // mutation: leave the kept outcome of a session file that was deleted by hand, or delete the
    // outcome of a session that still has its file.
    #[test]
    fn a_flush_deletes_the_kept_outcome_of_a_session_file_removed_by_hand() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        add(&t, "s2", B, "b\n", 2);
        batch::write_last(t.repo.path(), "s1", "failed", "no commits today").unwrap();
        batch::write_last(t.repo.path(), "s2", "failed", "no commits today").unwrap();
        // The torn-line exit: the operator deletes the session file of s1.
        std::fs::remove_file(t.repo.path().join(BATCH_DIR).join("s1.jsonl")).unwrap();
        let _ = run_session(&t, "s3");
        let dir = t.repo.path().join(BATCH_DIR);
        assert!(!dir.join("s1.last").exists(), "s1 has no file left");
        assert!(dir.join("s2.last").exists(), "s2 still has its records");
    }

    // mutation: delete `report.failed = Some(reason)` for a NotCommitted.
    #[test]
    fn a_commit_step_refused_for_another_reason_reports_it_and_keeps_every_record() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        // A co-author id with a control character: the commit step refuses the message.
        let odd = "s\u{1b}2";
        write_as(&t, odd, Some(8), "bugs", "edit", A, Some("a2\n"), 2);
        let (one, two) = (file_text(&t, "s1").unwrap(), file_text(&t, odd).unwrap());
        let before = head(&t);
        let report = run_session(&t, "s1");
        let why = report.failed.clone().expect("the refusal is reported");
        assert!(why.contains("not one line of text"), "{why}");
        assert_eq!((&report.sha, &report.moved), (&None, &None));
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(head(&t), before);
        assert_eq!(file_text(&t, "s1").as_deref(), Some(one.as_str()));
        assert_eq!(file_text(&t, odd).as_deref(), Some(two.as_str()));
    }

    // D3 step 2 and D5: a sweep takes the chains of dead sessions, and a chain is taken whole, whatever
    // sessions it holds. D3 rejects committing only chains whose every record is the flusher's (two
    // sessions editing one entry would each wait for the other), and D5 names no rule that keeps a
    // chain back for a live session in it. So a chain a dead session shares with a live one is
    // committed by the sweep, with the live session as a co-author; the live session's own chains stay.
    // mutation: `any` becomes `all` in the choice of chains.
    #[test]
    fn dead_sweep_takes_a_chain_a_dead_session_shares_with_a_live_one_whole() {
        let t = repo();
        add(&t, "gone", A, "a\n", 1);
        write_as(
            &t,
            "running",
            Some(9),
            "bugs",
            "edit",
            A,
            Some("a by running\n"),
            2,
        );
        add(&t, "running", B, "b\n", 3);
        let later = SystemTime::now() + SWEEP_QUIET + Duration::from_secs(60);
        let liveness = |sid: &str| match sid {
            "running" => Liveness::Live { pid: 9 },
            _ => Liveness::Dead,
        };
        let report = run(&t, &Flusher::DeadSweep, &liveness, later).unwrap();
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(show(&t, A), "a by running");
        assert_eq!(file_text(&t, "gone"), None);
        let left = file_text(&t, "running").expect("the live session's own chain stays");
        assert_eq!(left.lines().count(), 1, "{left}");
        assert!(left.contains(B) && !left.contains(A), "{left}");
        let msg = message(&t, "HEAD");
        assert!(msg.contains("Co-Authored-Session-Id: gone"), "{msg}");
        assert!(msg.contains("Co-Authored-Session-Id: running"), "{msg}");
    }

    // ---- which chains a flush takes ---------------------------------------------------------

    // mutation: a session flush takes every chain.
    #[test]
    fn a_session_flush_leaves_the_chains_of_another_live_session_alone() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        write_as(&t, "s2", Some(8), "bugs", "new", B, Some("b\n"), 2);
        let theirs = file_text(&t, "s2").unwrap();
        let report = run_session(&t, "s1");
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(t.g(&["ls-tree", "--name-only", "HEAD", B]), "");
        assert_eq!(file_text(&t, "s2").as_deref(), Some(theirs.as_str()));
        assert!(!message(&t, "HEAD").contains("s2"));
    }

    // ---- the lock --------------------------------------------------------------------------

    // mutation: `let _lock = take_at(..)` becomes `let _ = take_at(..)`, or the lock is skipped.
    #[tokio::test]
    async fn a_second_flush_waits_for_the_lock_then_finds_nothing() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let root = t.repo.path();
        let lock_held_at_commit = std::cell::Cell::new(None);
        let probe = |first: &str| {
            if first == "update-ref" {
                use fs4::fs_std::FileExt;
                let file = crate::agent::open_lock_file(root).unwrap();
                lock_held_at_commit.set(Some(file.try_lock_exclusive().is_err()));
            }
        };
        let git = t.git().with_before(&probe);
        let first = crate::cli::write_lock::take_at(root, Duration::from_secs(1), "a first flush")
            .await
            .unwrap();
        let before = head(&t);
        let waiting = Duration::from_secs(20);
        let who = session("s1");
        let (report, ()) = tokio::join!(
            flush_with(&git, root, &who, &live, &never, SystemTime::now(), waiting),
            async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                assert_eq!(head(&t), before, "the flush waits for the lock");
                drop(first);
            }
        );
        let report = report.unwrap();
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(
            lock_held_at_commit.get(),
            Some(true),
            "the lock is held at the commit"
        );
        let again = flush_with(
            &t.git(),
            root,
            &who,
            &live,
            &never,
            SystemTime::now(),
            waiting,
        )
        .await
        .unwrap();
        assert_eq!(again, FlushReport::default());
    }

    // ---- holds and liveness ------------------------------------------------------------------

    // mutation: read any non-zero exit as "no hold", or skip the id check.
    #[test]
    fn hold_exists_is_true_for_a_hold_and_false_for_none() {
        let t = repo();
        let root = t.repo.path();
        t.g(&["update-ref", "refs/holds/sid-a", "HEAD"]);
        assert!(hold_exists(root, "sid-a"));
        assert!(!hold_exists(root, "sid-b"));
        // An id that is not a session id counts as held.
        for bad in ["", "-x", "../sid-a", "a b", "a\0b", "sid/a"] {
            assert!(hold_exists(root, bad), "{bad:?}");
        }
        // A lookup that fails counts as held.
        let not_a_repo = tempfile::tempdir().unwrap();
        assert!(hold_exists(not_a_repo.path(), "sid-b"));
    }

    // ---- the command line ----------------------------------------------------------------------

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    fn flush_for(session: Option<&str>) -> Result<Ask, String> {
        Ok(Ask::Flush {
            session: session.map(str::to_string),
        })
    }

    // mutation: take a word that is neither --session, --json nor help as a session id, or swap
    // the refusal texts.
    #[test]
    fn the_words_after_flush_are_session_json_and_help_only() {
        assert_eq!(parse_words(&words(&[])), flush_for(None));
        assert_eq!(
            parse_words(&words(&["--session", "s1"])),
            flush_for(Some("s1"))
        );
        assert_eq!(
            parse_words(&words(&["--session=s1", "--json"])),
            flush_for(Some("s1"))
        );
        assert_eq!(
            parse_words(&words(&["--json", "--session", "s1"])),
            flush_for(Some("s1"))
        );
        assert_eq!(parse_words(&words(&["--json"])), flush_for(None));
        assert_eq!(parse_words(&words(&["--help"])), Ok(Ask::Help));
        assert_eq!(parse_words(&words(&["-h"])), Ok(Ask::Help));
        let needs_id = "--session needs a session id";
        let unknown = |w: &str| {
            format!("flush takes --session <id>, --json and --help only; {w:?} is none of them")
        };
        let project = |w: &str| {
            format!(
                "flush reads {w} only before --session, because the words after --session belong \
                 to flush: put --project before --session"
            )
        };
        for (bad, text) in [
            (&["--session"][..], needs_id.to_string()),
            (&["--session", ""], needs_id.to_string()),
            (&["--session="], needs_id.to_string()),
            (
                &["--session", "a", "--session", "b"],
                "--session is given twice".to_string(),
            ),
            (&["--sesion", "a"], unknown("--sesion")),
            (&["s1"], unknown("s1")),
            (
                &["--session", "s1", "--project", "/x"],
                project("--project"),
            ),
            (&["--session=s1", "--project=/x"], project("--project=/x")),
        ] {
            assert_eq!(
                parse_words(&words(bad)),
                Err(text),
                "the refusal text of {bad:?}"
            );
        }
    }

    // mutation: drop the ordering note or the dropped-count note from the usage.
    #[test]
    fn the_usage_names_the_flag_order_the_sweep_mark_and_the_dropped_count() {
        assert!(
            FLUSH_USAGE
                .starts_with("codescout box flush [--project <root>] [--session <id>] [--json]\n"),
            "{FLUSH_USAGE}"
        );
        assert!(
            FLUSH_USAGE.contains("--project <root> goes before --session <id>"),
            "{FLUSH_USAGE}"
        );
        assert!(
            FLUSH_USAGE.contains("start with `sweep: `")
                && FLUSH_USAGE.contains("dropped count adds the paths of both runs"),
            "{FLUSH_USAGE}"
        );
    }

    // mutation: drop the equality check, or accept a flag when the environment id is unset.
    #[test]
    fn the_session_id_is_the_environment_id_and_a_flag_may_only_repeat_it() {
        assert_eq!(session_for(None, Some("s1")), Ok("s1".to_string()));
        assert_eq!(session_for(Some("s1"), Some("s1")), Ok("s1".to_string()));
        let unset = session_for(None, None).unwrap_err();
        assert!(unset.starts_with("flush needs a session id; "), "{unset}");
        assert!(unset.contains("CLAUDE_CODE_SESSION_ID"), "{unset}");
        // A flag cannot stand in for the environment: the hooks stamp `Session-Id` from it.
        let flag_only = session_for(Some("s1"), None).unwrap_err();
        assert!(
            flag_only.starts_with("flush needs a session id; "),
            "{flag_only}"
        );
        assert!(flag_only.contains("s1"), "{flag_only}");
        let differ = session_for(Some("s2"), Some("s1")).unwrap_err();
        assert!(differ.starts_with("flush needs a session id; "), "{differ}");
        assert!(differ.contains("s1") && differ.contains("s2"), "{differ}");
    }

    fn committed_report() -> FlushReport {
        FlushReport {
            sha: Some("0123456789abcdef0123456789abcdef01234567".into()),
            committed: vec![A.into(), OLD.into()],
            boxes: vec!["bugs".into(), "frictions".into()],
            ..FlushReport::default()
        }
    }

    // mutation: print the full id, or the paths unindented, or drop the box list.
    #[test]
    fn a_commit_prints_its_count_boxes_short_id_and_paths() {
        let (out, reason) = conclude(Ok(committed_report()), None, false);
        assert_eq!(out.code, 0);
        assert_eq!(
            out.stdout,
            format!("committed 2 entries in bugs, frictions: 0123456\n  {A}\n  {OLD}\n")
        );
        assert_eq!(reason, "");
    }

    // mutation: print a line when nothing is pending, or none when something is.
    #[test]
    fn a_flush_with_nothing_pending_says_so() {
        let (out, _) = conclude(Ok(FlushReport::default()), None, false);
        assert_eq!((out.code, out.stdout.as_str()), (0, "nothing to commit\n"));
        // Records that only the working tree already settled are something.
        let done = FlushReport {
            done: vec![A.into()],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(done), None, false);
        assert!(!out.stdout.contains("nothing to commit"), "{}", out.stdout);
    }

    // mutation: print the done paths one by one, or print the dropped line for none.
    #[test]
    fn done_stuck_and_torn_chains_are_one_line_each_and_exit_0() {
        let report = FlushReport {
            done: vec![A.into(), B.into()],
            stuck: vec![(OLD.into(), "HEAD holds a version nobody recorded".into())],
            torn: vec![("s1.jsonl".into(), 2)],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(report), None, false);
        assert_eq!(out.code, 0, "stuck paths are printed, not errors");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert!(
            lines.contains(&"dropped the records of 2 paths the working tree already matches"),
            "{lines:?}"
        );
        assert!(
            lines.contains(&format!("stuck: {OLD}: HEAD holds a version nobody recorded").as_str()),
            "{lines:?}"
        );
        assert!(lines.contains(&"torn: s1.jsonl:2 skipped"), "{lines:?}");
        assert!(
            !out.stdout.contains(A),
            "a done path is not listed: {lines:?}"
        );
        assert_eq!(lines.len(), 3, "{lines:?}");
    }

    // mutation: print a committed line for a moved HEAD, or exit non-zero.
    #[test]
    fn a_moved_head_is_its_own_line_with_no_committed_line_and_exit_0() {
        let report = FlushReport {
            moved: Some("HEAD moved during the commit (it was abc); nothing was committed".into()),
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(report), None, false);
        assert_eq!(out.code, 0);
        assert_eq!(
            out.stdout,
            "NOT COMMITTED — HEAD moved during the commit (it was abc); nothing was committed\n"
        );
    }

    // mutation: exit 0 for a failed commit step, or print its reason without the reason row.
    #[test]
    fn a_failed_commit_step_exits_1_and_names_the_reason() {
        let report = FlushReport {
            failed: Some("git commit refused: no commits today".into()),
            ..FlushReport::default()
        };
        let (out, reason) = conclude(Ok(report), None, false);
        assert_eq!(out.code, 1);
        assert_eq!(out.stdout, "failed: git commit refused: no commits today\n");
        assert_eq!(reason, "git commit refused: no commits today");
    }

    // mutation: drop the stands text, or exit 0 for it.
    #[test]
    fn a_commit_that_stands_prints_its_note_and_the_commit_line() {
        let report = FlushReport {
            sha: None,
            committed: vec![A.into()],
            boxes: vec!["bugs".into()],
            stands: Some("git commit succeeded but its commit cannot be identified".into()),
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(report), None, false);
        assert_eq!(out.code, 1);
        assert!(
            out.stdout.contains("stands: git commit succeeded but"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.starts_with("committed 1 entries in bugs: "),
            "{}",
            out.stdout
        );
    }

    // mutation: let the sweep's error fail the command or hide the flush's result.
    #[test]
    fn a_sweep_that_fails_is_a_line_and_never_a_failure_of_the_command() {
        let (out, reason) = conclude(
            Ok(committed_report()),
            Some(Err(anyhow::anyhow!("a session file is unreadable"))),
            false,
        );
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.starts_with("committed 2 entries"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout
                .lines()
                .any(|l| l == "sweep: a session file is unreadable"),
            "{}",
            out.stdout
        );
        assert_eq!(reason, "");
        // The sweep's own failed commit step is a line too.
        let failed = FlushReport {
            failed: Some("git commit refused".into()),
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(committed_report()), Some(Ok(failed)), false);
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout
                .lines()
                .any(|l| l == "sweep: failed: git commit refused"),
            "{}",
            out.stdout
        );
    }

    // mutation: read a repository with no commit as a failure (exit 1), or any error as a refusal.
    #[test]
    fn an_error_of_the_flush_exits_1_and_a_missing_commit_is_a_refusal() {
        let (out, reason) = conclude(Err(anyhow::anyhow!("the lock is busy")), None, false);
        assert_eq!(out.code, 1);
        assert_eq!(out.stdout, "failed: the lock is busy\n");
        assert_eq!(reason, "the lock is busy");
        let (out, reason) = conclude(Err(NoCommit.into()), None, false);
        assert_eq!(out.code, 2);
        assert!(
            out.stdout.starts_with("NOT DONE — HEAD names no commit"),
            "{}",
            out.stdout
        );
        assert!(reason.starts_with("HEAD names no commit"), "{reason}");
    }

    // mutation: print the torn lines of both runs, or omit the sweep from --json.
    #[test]
    fn json_carries_the_report_of_each_run() {
        let sweep = FlushReport {
            committed: vec![B.into()],
            torn: vec![("s1.jsonl".into(), 2)],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(committed_report()), Some(Ok(sweep)), true);
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v["flush"]["sha"],
            "0123456789abcdef0123456789abcdef01234567"
        );
        assert_eq!(v["flush"]["committed"], serde_json::json!([A, OLD]));
        assert_eq!(v["sweep"]["committed"], serde_json::json!([B]));
        assert!(v["sweep_error"].is_null(), "{v}");
        let (out, _) = conclude(
            Ok(FlushReport::default()),
            Some(Err(anyhow::anyhow!("boom"))),
            true,
        );
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(v["sweep"].is_null(), "{v}");
        assert_eq!(v["sweep_error"], "boom");
        assert_eq!(out.code, 0);
    }

    // The same torn line is in both runs' reports and is printed once.
    #[test]
    fn a_torn_line_both_runs_saw_is_printed_once() {
        let torn = FlushReport {
            torn: vec![("s1.jsonl".into(), 2)],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(torn.clone()), Some(Ok(torn)), false);
        assert_eq!(out.stdout.matches("torn: s1.jsonl:2 skipped").count(), 1);
    }

    fn command(
        t: &T,
        w: &[&str],
        env_id: Option<&str>,
        liveness: &dyn Fn(&str) -> Liveness,
        now: SystemTime,
    ) -> (crate::cli::hot_view::Outcome, String) {
        futures_block(flush_command(
            t.repo.path(),
            &words(w),
            env_id,
            w.contains(&"--json"),
            liveness,
            &never,
            now,
        ))
    }

    fn futures_block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    // mutation: flush for the flag's id, or without an environment id.
    #[test]
    fn the_command_refuses_without_a_session_id_or_with_a_flag_that_differs() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        let before = head(&t);
        for (w, env_id, needle) in [
            (&[][..], None, "CLAUDE_CODE_SESSION_ID"),
            (&["--session", "s1"][..], None, "s1"),
            (&["--session", "s2"][..], Some("s1"), "s2"),
            (&["extra"][..], Some("s1"), "\"extra\""),
        ] {
            let (out, reason) = command(&t, w, env_id, &live, SystemTime::now());
            assert_eq!(out.code, 2, "{w:?}: {}", out.stdout);
            assert!(
                out.stdout.starts_with("NOT DONE — "),
                "{w:?}: {}",
                out.stdout
            );
            assert!(out.stdout.contains(needle), "{w:?}: {}", out.stdout);
            assert_eq!(out.stdout.lines().count(), 1, "{}", out.stdout);
            assert!(!reason.is_empty());
        }
        assert_eq!(head(&t), before, "nothing was committed");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
        // Under --json the refusal is one object.
        let (out, _) = command(&t, &["--json"], None, &live, SystemTime::now());
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(out.code, 2);
        assert!(
            v["not_done"].as_str().unwrap().starts_with("flush needs"),
            "{v}"
        );
    }

    // mutation: skip the sweep, or give the flusher a pid the registry did not name.
    // mutation: skip the sweep, give the flusher a pid the registry did not name, run the sweep
    // first, or leave its lines unmarked.
    #[test]
    fn the_command_flushes_the_session_then_sweeps_the_sessions_that_are_gone() {
        let t = repo();
        add(&t, "mine", A, "a\n", 1);
        write_as(&t, "gone", Some(9), "bugs", "new", B, Some("b\n"), 2);
        let before = commits(&t);
        let registry = |s: &str| match s {
            "mine" => Liveness::Live { pid: 7 },
            _ => Liveness::Dead,
        };
        // An hour and a bit on, so the quiet rule of the sweep holds for the session file.
        let later = SystemTime::now() + SWEEP_QUIET + Duration::from_secs(60);
        let (out, _) = command(&t, &[], Some("mine"), &registry, later);
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(
            commits(&t),
            before + 2,
            "one commit per run: {}",
            out.stdout
        );
        assert_eq!(show(&t, A), "a");
        assert_eq!(show(&t, B), "b");
        assert_eq!(file_text(&t, "mine"), None);
        assert_eq!(file_text(&t, "gone"), None);
        // The session's run comes first, then the sweep's, whose lines carry the sweep mark.
        let sha_of = |rev: &str| t.g(&["rev-parse", "--short=7", rev]);
        assert_eq!(
            out.stdout,
            format!(
                "committed 1 entries in bugs: {}\n  {A}\nsweep: committed 1 entries in bugs: {}\n  {B}\n",
                sha_of("HEAD~1"),
                sha_of("HEAD")
            )
        );
    }

    // mutation: leave a line of the sweep unmarked, or mark a line of the session's own run.
    #[test]
    fn every_line_of_the_sweep_carries_the_sweep_mark_and_the_flushs_own_do_not() {
        let own = FlushReport {
            stuck: vec![(A.into(), "why a".into())],
            moved: Some("HEAD moved during the commit (it was a); nothing was committed".into()),
            ..FlushReport::default()
        };
        let swept = FlushReport {
            sha: Some("0123456789abcdef0123456789abcdef01234567".into()),
            committed: vec![B.into()],
            boxes: vec!["bugs".into()],
            stands: Some("a note".into()),
            moved: Some("HEAD moved during the commit (it was b); nothing was committed".into()),
            failed: Some("it failed".into()),
            stuck: vec![(OLD.into(), "why old".into())],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(own), Some(Ok(swept)), false);
        assert_eq!(
            out.stdout,
            format!(
                "NOT COMMITTED — HEAD moved during the commit (it was a); nothing was committed\n\
                 stuck: {A}: why a\n\
                 sweep: committed 1 entries in bugs: 0123456\n  {B}\n\
                 sweep: stands: a note\n\
                 sweep: NOT COMMITTED — HEAD moved during the commit (it was b); nothing was committed\n\
                 sweep: failed: it failed\n\
                 sweep: stuck: {OLD}: why old\n"
            )
        );
        assert_eq!(out.code, 0, "the sweep's failure is not the command's");
    }

    // The dropped count is one line, the sum of the paths both runs found done.
    // mutation: print the session's count only, or one line per run.
    #[test]
    fn the_dropped_line_adds_the_paths_of_both_runs() {
        let own = FlushReport {
            done: vec![A.into()],
            ..FlushReport::default()
        };
        let swept = FlushReport {
            done: vec![B.into(), OLD.into()],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(own), Some(Ok(swept)), false);
        assert_eq!(
            out.stdout,
            "dropped the records of 3 paths the working tree already matches\n"
        );
        // A sweep alone with done chains still has something: no `nothing to commit`.
        let swept = FlushReport {
            done: vec![B.into()],
            ..FlushReport::default()
        };
        let (out, _) = conclude(Ok(FlushReport::default()), Some(Ok(swept)), false);
        assert_eq!(
            out.stdout,
            "dropped the records of 1 paths the working tree already matches\n"
        );
    }

    // mutation: pass the flusher no pid when the registry names one.
    #[test]
    fn the_flusher_carries_the_pid_the_registry_names() {
        let t = repo();
        // Records of the id from before a `/clear`: another id, the pid of the live process.
        write_as(
            &t,
            "before-clear",
            Some(7),
            "bugs",
            "new",
            A,
            Some("a\n"),
            1,
        );
        let registry = |s: &str| match s {
            "after-clear" => Liveness::Live { pid: 7 },
            _ => Liveness::Unknown,
        };
        let (out, _) = command(&t, &[], Some("after-clear"), &registry, SystemTime::now());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(show(&t, A), "a");
        assert_eq!(file_text(&t, "before-clear"), None);
    }

    fn flush_args(rest: &[&str]) -> BoxArgs {
        BoxArgs {
            key: Some("flush".into()),
            verb: rest.first().map(|s| s.to_string()),
            args: rest.iter().skip(1).map(|s| s.to_string()).collect(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        }
    }

    // mutation: leave `flush` out of the root commands, so a box of that name could be opened.
    #[test]
    fn flush_is_routed_as_the_binarys_own_command() {
        use super::super::{answer_of, evaluate, is_root_command, usage_input, wants_json, Answer};
        let args = flush_args(&["--session", "s1", "--json"]);
        assert!(is_flush(&args));
        assert!(is_root_command(&args));
        assert_eq!(answer_of(&args), Answer::Whole);
        assert!(wants_json(&args), "a --json after the first word counts");
        assert!(!is_flush(&BoxArgs {
            key: Some("bugs".into()),
            ..flush_args(&[])
        }));
        // One row of the usage log, as the verb `flush` of no box, with the words it took.
        let row = usage_input(&args).unwrap();
        assert_eq!(row["key"], serde_json::Value::Null);
        assert_eq!(row["verb"], "flush");
        assert_eq!(row["args"], serde_json::json!(["--session", "s1"]));
        // The synchronous path never flushes.
        let t = repo();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let out = evaluate(
            &flush_args(&[]),
            t.repo.path(),
            day,
            Err("no binary in a test"),
        );
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
    }

    // mutation: ask `first_box_call` in `flush_run`, which records the call and prints a card.
    #[test]
    fn a_flush_is_not_a_first_box_call() {
        use super::super::core::first_box_call;
        let t = repo();
        add(&t, "flush-first-call", A, "a\n", 1);
        let hints = tempfile::tempdir().unwrap();
        let session = Session::new(
            Some("flush-first-call".into()),
            Some(hints.path().to_path_buf()),
        );
        let home = tempfile::tempdir().unwrap();
        let done = futures_block(flush_run_at(
            &flush_args(&[]),
            t.repo.path(),
            &session,
            Some(home.path().to_path_buf()),
        ));
        assert_eq!(done.outcome.code, 0, "{}", done.outcome.stdout);
        assert!(
            done.outcome
                .stdout
                .starts_with("committed 1 entries in bugs: "),
            "no card first: {}",
            done.outcome.stdout
        );
        assert_eq!(show(&t, A), "a");
        assert_eq!(
            done.root.as_deref(),
            Some(t.repo.path().canonicalize().unwrap().as_path())
        );
        // The call recorded nothing: the next box call is still the first one.
        assert!(first_box_call(&session), "flush recorded a first call");
    }

    // mutation: print the usage and then flush, or flush for a help request.
    #[test]
    fn help_prints_the_usage_and_flushes_nothing() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let before = head(&t);
        for w in [&["--help"][..], &["-h"]] {
            let (out, _) = command(&t, w, Some("s1"), &live, SystemTime::now());
            assert_eq!((out.code, out.stdout.as_str()), (0, FLUSH_USAGE), "{w:?}");
        }
        assert_eq!(head(&t), before);
        assert!(file_text(&t, "s1").is_some());
    }
}
