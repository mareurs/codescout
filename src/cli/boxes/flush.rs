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
use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use serde::Serialize;

use super::batch::{self, BatchRecord, Chain, RecordSet, Verdict, BATCH_DIR};
use super::commit::{commit_blobs, head_moved, CommitOutcome, Git, StagedBlob};
use crate::librarian::session_registry::ClaimLiveness;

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

/// Whether a session is running, as the session registry tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Liveness {
    Live {
        pid: i64,
    },
    Dead,
    /// The registries searched here do not know the session.
    Unknown,
}

/// The [`Liveness`] of a registry answer: `UnresolvableHere` is `Unknown`.
pub fn liveness_of(claim: &ClaimLiveness) -> Liveness {
    match claim {
        ClaimLiveness::Live { pid, .. } => Liveness::Live { pid: *pid },
        ClaimLiveness::Dead { .. } => Liveness::Dead,
        ClaimLiveness::UnresolvableHere { .. } => Liveness::Unknown,
    }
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
}

/// Whether the session `sid` holds a publish hold (`refs/holds/<sid>` in the repository at
/// `root`). An id that is not a session id, or a lookup that fails for any reason other than "no
/// such ref", counts as held: a flush must not publish what a hold may cover.
pub fn hold_exists(root: &Path, sid: &str) -> bool {
    // The session id grammar of `scripts/publish-identity.sh`: letters, digits and `-`.
    let usable = !sid.is_empty()
        && !sid.starts_with('-')
        && sid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !usable {
        return true;
    }
    let name = format!("refs/holds/{sid}");
    match batch::git(root)
        .args(["show-ref", "--exists", &name])
        .output()
    {
        // `--exists` exits 0 for a ref that exists and 2 for one that does not; anything else
        // (no repository, a git without `--exists`) is a lookup that failed.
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
        return Ok(report);
    }
    // Every check below reads this commit, and the commit step must stand on it too.
    let base = head_commit(root)?;

    // Each session's hold is looked up once.
    let holds: RefCell<BTreeMap<String, bool>> = RefCell::default();
    let held_once = |sid: &str| -> bool {
        if let Some(h) = holds.borrow().get(sid) {
            return *h;
        }
        let h = held(sid);
        holds.borrow_mut().insert(sid.to_string(), h);
        h
    };

    let mut eligible: Vec<&Chain> = Vec::new();
    let mut settled: BTreeSet<String> = BTreeSet::new();
    for chain in taken {
        let path = &chain.path;
        let verdict = match (
            batch::head_blob(root, &base, path),
            batch::blob_of(root, path),
        ) {
            (Ok(head), Ok(work)) => batch::judge(chain, &head, &work, &held_once),
            (Err(e), _) | (_, Err(e)) => Verdict::Stuck(format!(
                "{path} cannot be read ({e:#}); commit it by hand to settle it"
            )),
        };
        match verdict {
            Verdict::Eligible => eligible.push(chain),
            Verdict::Done => {
                report.done.push(path.clone());
                settled.insert(path.clone());
            }
            Verdict::Stuck(why) => report.stuck.push((path.clone(), why)),
        }
    }
    if !eligible.is_empty() {
        commit_eligible(git, who, &base, &eligible, &mut report, &mut settled)?;
    }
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
/// `now`. A file changed after `now` (a clock step) is not quiet.
fn swept_sessions(
    root: &Path,
    set: &RecordSet,
    liveness: &dyn Fn(&str) -> Liveness,
    now: SystemTime,
) -> Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for sid in set.by_session.keys() {
        if matches!(liveness(sid), Liveness::Live { .. }) {
            continue;
        }
        let name = format!("{BATCH_DIR}/{sid}.jsonl");
        let modified = std::fs::metadata(root.join(&name))
            .and_then(|m| m.modified())
            .with_context(|| format!("cannot read the change time of {name}"))?;
        if now
            .duration_since(modified)
            .is_ok_and(|age| age >= SWEEP_QUIET)
        {
            out.insert(sid.clone());
        }
    }
    Ok(out)
}

/// The commit `HEAD` names. A repository with no commit is an error: a flush commits on top of
/// `HEAD`.
fn head_commit(root: &Path) -> Result<String> {
    let out = batch::git(root)
        .args(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .output()
        .context("cannot run git rev-parse")?;
    if !out.status.success() {
        bail!(
            "HEAD names no commit: the repository has no commit yet, and a flush commits on top \
             of HEAD; make the first commit, then run the flush again"
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Commit the `eligible` chains, judged against `base`, in one commit on `base`, and record in
/// `report` and `settled` what the commit step did. A path goes into `settled` (its records are
/// removed) only when `HEAD` carries its recorded blob.
fn commit_eligible(
    git: &Git<'_>,
    who: &Flusher,
    base: &str,
    eligible: &[&Chain],
    report: &mut FlushReport,
    settled: &mut BTreeSet<String>,
) -> Result<()> {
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
    sessions.into_iter().collect()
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

    const A: &str = "docs/trackers/ledgers/l/a.md";
    const B: &str = "docs/trackers/ledgers/l/b.md";
    const OLD: &str = "docs/trackers/ledgers/l/old.md";

    // ---- the commit -----------------------------------------------------------------------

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

    // mutation: name only the first box, or leave the subject's box list unsorted.
    #[test]
    fn entries_of_two_batched_boxes_in_one_turn_make_one_commit_whose_subject_names_both() {
        let t = repo();
        let before = commits(&t);
        let f = "docs/trackers/ledgers/f/x.md";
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

    // mutation: remove the records when the commit step fails.
    #[test]
    fn head_moving_during_flush_undoes_the_commit_and_keeps_every_record() {
        let t = repo();
        add(&t, "s1", A, "a\n", 1);
        let records = file_text(&t, "s1").unwrap();
        t.write("peer.txt", "peer\n");
        let fired = std::cell::Cell::new(false);
        let peer = |first: &str| {
            if first == "commit" && !fired.replace(true) {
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
        // Window 3: the move is caught after `git commit`, by the undo in `land`.
        let moved = report.moved.clone().expect("HEAD moved is reported");
        assert!(
            moved.contains("was undone"),
            "the undo caught it, not a pre-check: {moved}"
        );
        assert_eq!(report.failed, None, "HEAD moving is not a failure");
        assert_eq!(report.sha, None);
        assert!(report.committed.is_empty(), "{report:?}");
        assert_eq!(message(&t, "HEAD"), "peer", "the flush commit is undone");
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
            .map(|i| format!("docs/trackers/ledgers/l/e{i:03}.md"))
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
        assert_eq!(show(&t, OLD), "peer");
        assert_eq!(file_text(&t, "s1").as_deref(), Some(records.as_str()));
    }

    // mutation: settle every eligible chain when the commit stands.
    #[test]
    fn a_commit_that_stands_removes_only_the_records_of_the_paths_head_holds_as_recorded() {
        let t = repo();
        // The message loses its nonce trailer, so the commit cannot be identified and stands.
        hook(&t, "commit-msg", "printf 'rewritten\\n' > \"$1\"");
        add(&t, "s1", A, "a\n", 1);
        add(&t, "s1", B, "b\n", 2);
        let fired = std::cell::Cell::new(false);
        // After the commit, as its nonce is looked up: a peer commits another version of B.
        let peer = |first: &str| {
            if first == "log" && !fired.replace(true) {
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
        assert!(note.contains("cannot be identified"), "{note}");
        assert_eq!(report.committed, vec![A.to_string()]);
        assert_eq!(show(&t, A), "a");
        assert_eq!(show(&t, B), "peer b");
        let left = file_text(&t, "s1").expect("B's record stays");
        assert_eq!(left.lines().count(), 1, "{left}");
        assert!(left.contains(B) && !left.contains(A), "{left}");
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
            if first == "commit" {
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

    // mutation: map `UnresolvableHere` to `Live` or `Dead`.
    #[test]
    fn liveness_of_maps_the_registry_answer() {
        use crate::librarian::session_registry::SessionRegistry;
        struct NoProc;
        impl crate::librarian::session_registry::ProcProbe for NoProc {
            fn starttime(&self, _: i64) -> Option<String> {
                None
            }
            fn socket_exists(&self, _: &str) -> bool {
                false
            }
        }
        let empty = SessionRegistry::load(&[]);
        assert_eq!(
            liveness_of(&empty.resolve("nobody", &NoProc)),
            Liveness::Unknown
        );
        let live = ClaimLiveness::Live {
            pid: 42,
            name: None,
            cwd: None,
            address: String::new(),
        };
        assert_eq!(liveness_of(&live), Liveness::Live { pid: 42 });
        let dead = ClaimLiveness::Dead {
            pid: 42,
            name: None,
            reason: crate::librarian::session_registry::DeadReason::ProcessGone,
        };
        assert_eq!(liveness_of(&dead), Liveness::Dead);
    }
}
