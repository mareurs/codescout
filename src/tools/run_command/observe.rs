//! Observe working-tree changes across a foreground `run_command` call.
//!
//! The server takes a `git status` snapshot before and after the command and records the paths
//! whose on-disk [`FileStat`] (`len`, `mtime_ns`, plus `ctime_ns` and `ino` on Unix) changed:
//!
//! - each path in `overlay_edit`, so that peer sessions see it as "changed during run_command";
//! - whether there was any, in `usage.db`'s `observed_changed` through `usage::observed`.
//!
//! No caller declares what its command does: the snapshots answer for every command they can see
//! (`2026-12-27-run-command-observes-what-changed-the-caller-declares` in
//! `knowledge/adr`). One key is still read: `effect: "read"`, which the schema does not list, means
//! "take no snapshot".
//!
//! # What is recorded and what is not
//!
//! Recorded: a path that newly appears in `git status` with a fresh inode change timestamp, or that
//! was listed before and has a different stat afterwards, deletions and reverts included (`chmod`
//! and hard-link changes also update `ctime` on Unix).
//!
//! NOT recorded, because the on-disk stat is unchanged: index-only transitions such as `git add`
//! (` M` -> `M `), `git reset --soft HEAD~1`, `git reset HEAD~1`, `git rm --cached`, and commits
//! (including a peer committing its own dirty file mid-command). Clean-tree `HEAD` moves
//! (`git checkout`, `git pull`) are not tracked either: in a shared checkout a peer committing
//! mid-command advances `HEAD` without this command touching any files.
//!
//! # What a value does and does not mean
//!
//! - changed: a listed path differed between the two snapshots. It does NOT say the command did it:
//!   on a checkout shared with other sessions, a peer's shell or native edit that lands during the
//!   call reads identically. (A path that a peer recorded with codescout's own edit tools during the
//!   call is left to that peer.) The longer the command, the likelier this is.
//! - unchanged: every listed path was the same at both instants. It does NOT say the command wrote
//!   nothing. Blind spots: gitignored paths (`target/`, `.codescout/`); anything outside the
//!   observed checkout; a clean-tree `HEAD` move; a change that was undone before the second
//!   snapshot; and on non-Unix a rewrite of an already-dirty file that leaves size and mtime
//!   unchanged.
//! - no value: nothing was observed. The call ran in the background (it returns before the command
//!   finishes, so "unchanged" would be a false reassurance), named a buffer handle (a query of
//!   captured output, not a tree operation), said `effect: "read"`, has no session, was refused or
//!   failed, was HELD for acknowledgement (it ran nothing; its `@ack_*` replay is observed instead),
//!   starts with a `cd` that cannot be resolved, or a snapshot could not be taken (not a git
//!   checkout, `git` missing, more than [`MAX_OVERLAY_STATUS_ENTRIES`] dirty entries, the
//!   [`OVERLAY_SNAPSHOT_TIMEOUT`] budget exceeded).
//!
//! # Cost, and its bound
//!
//! `GIT_OPTIONAL_LOCKS=0` stops `git status` from refreshing the index — otherwise an observation
//! would contend with a peer's `git commit` for `index.lock`. A snapshot that does not finish in
//! [`OVERLAY_SNAPSHOT_TIMEOUT`] is killed and records nothing; it can never fail the command, only
//! forgo its observation. The checkout root is resolved in pure Rust (no `git rev-parse`
//! subprocess), and one command records at most [`MAX_OVERLAY_SHELL_EDITS`] paths.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{parse_bool_param, ToolContext};

/// Longest one snapshot's `git status` may take, so that a slow or huge untracked tree
/// never burns multiple seconds of foreground latency. Relaxed under `cfg(test)` so loaded
/// parallel test runs do not flake.
#[cfg(not(test))]
const OVERLAY_SNAPSHOT_TIMEOUT: Duration = Duration::from_millis(500);
#[cfg(test)]
const OVERLAY_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);

/// Tolerance for kernel coarse-clock lag (`CLOCK_REALTIME_COARSE` vs `CLOCK_REALTIME`, typically
/// 1–4 ms on Linux) when checking whether a path newly appearing in `git status` was actually
/// touched on disk during this command.
const COARSE_CLOCK_TOLERANCE_NS: i128 = 20_000_000; // 20 ms

/// Maximum changed working-tree paths recorded into `overlay_edit` by one `run_command` call.
// cap-class: NOT_A_CAP — bounds best-effort internal `overlay_edit` rows written per shell command; never shapes or truncates the command's response payload
const MAX_OVERLAY_SHELL_EDITS: usize = 256;

/// Maximum dirty/untracked entries stat-ed for one write-overlay snapshot before skipping cleanly.
// cap-class: NOT_A_CAP — bounds best-effort internal `symlink_metadata` stat work per write-overlay snapshot so huge dirty trees skip overlay tracking cleanly without delaying or shaping the command response
const MAX_OVERLAY_STATUS_ENTRIES: usize = 2048;

/// File metadata snapshot used to detect on-disk mutations even when `git status` letters stay
/// identical (e.g. rewriting an already-dirty file with the same length, `cp -p`, or `mv`), and
/// to reject index-only additions (`git reset --soft HEAD~1`, `git rm --cached`) whose inode was
/// never touched during the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStat {
    len: u64,
    mtime_ns: i128,
    #[cfg(unix)]
    ctime_ns: i128,
    #[cfg(unix)]
    ino: u64,
}

impl FileStat {
    /// Change timestamp compared against `started_ns` for paths newly appearing in `after`:
    /// `ctime` on Unix (updated by writes, `mv`, `cp -p`, and inode replacements even when `mtime`
    /// is preserved), `mtime` on non-Unix.
    fn change_ns(self) -> i128 {
        #[cfg(unix)]
        {
            self.ctime_ns
        }
        #[cfg(not(unix))]
        {
            self.mtime_ns
        }
    }
}

/// One path `git status` lists, with enough of its stat to see a second edit.
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    status: String,
    path: String,
    /// On-disk metadata via `symlink_metadata`, or `None` for a path that no longer exists
    /// (a deletion) or cannot be stat-ed.
    stat: Option<FileStat>,
}

/// A taken "before" snapshot, waiting for its "after".
pub(super) struct Observation {
    top: PathBuf,
    session_id: String,
    started_at: i64,
    started_ns: i128,
    before: Vec<Entry>,
}

/// A handle to one of the session's output buffers, anywhere in the command. Such a
/// command queries captured output (`grep PATTERN @cmd_ab12cd34`) and is by far the most
/// common `run_command` shape; a snapshot there would cost latency to learn nothing.
///
/// `@ack_*` is deliberately NOT here: an acknowledgement replay RUNS the held command, so
/// it is observed like any other call (see [`begin`]).
fn names_a_buffer_handle(command: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"@(?:cmd|file|tool|bg)_[0-9a-f]{8}").expect("valid regex"))
        .is_match(command)
}

/// Whether this call may take the two snapshots: a foreground command that names no buffer handle
/// and did not opt out with `effect: "read"` (a caller's way to keep a long wait from being named
/// for a peer's edit). Any other `effect` value changes nothing.
fn may_observe(input: &Value) -> bool {
    !parse_bool_param(&input["run_in_background"])
        && input["effect"].as_str() != Some("read")
        && input["command"]
            .as_str()
            .is_some_and(|command| !names_a_buffer_handle(command))
}

/// Run `cmd` and return its stdout, or `None` when it fails to spawn, exits non-zero, or
/// outlives `budget`. The child is killed when the timeout drops its future
/// (`kill_on_drop`), so a wedged process cannot outlive the snapshot that spawned it.
async fn output_within(mut cmd: tokio::process::Command, budget: Duration) -> Option<Vec<u8>> {
    cmd.stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(budget, cmd.output())
        .await
        .ok()?
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// Run `git <args>` in `dir` within `budget` and return its stdout, or `None` on any failure.
///
/// `GIT_OPTIONAL_LOCKS=0` is load-bearing: without it `git status` opportunistically
/// refreshes `.git/index`, which takes `index.lock` and would make an observation contend
/// with a peer's `git commit`. Pinned by
/// `a_snapshot_never_rewrites_the_index_it_is_observing`.
async fn git_with_timeout(dir: &Path, args: &[&str], budget: Duration) -> Option<Vec<u8>> {
    crate::tools::provenance_fence_context::prepare_git_observation().ok()?;
    let mut cmd = tokio::process::Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0");
    for v in crate::util::git_env::GIT_REDIRECTING_ENV {
        cmd.env_remove(v);
    }
    output_within(cmd, budget).await
}

fn system_time_ns(t: std::time::SystemTime) -> i128 {
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    }
}

fn now_unix_ns() -> i128 {
    system_time_ns(std::time::SystemTime::now())
}

/// Stat a single checkout-relative path via `symlink_metadata`, returning [`FileStat`] or `None`
/// if absent or unreadable.
fn stat_path(top: &Path, rel_path: &str) -> Option<FileStat> {
    let m = std::fs::symlink_metadata(top.join(rel_path)).ok()?;
    let mtime_ns = m.modified().ok().map_or(0, system_time_ns);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let ctime_ns = i128::from(m.ctime()) * 1_000_000_000 + i128::from(m.ctime_nsec());
        Some(FileStat {
            len: m.len(),
            mtime_ns,
            ctime_ns,
            ino: m.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        Some(FileStat {
            len: m.len(),
            mtime_ns,
        })
    }
}

/// Snapshot every dirty/untracked path `git status` lists under `top`, along with its status
/// letters and [`FileStat`] (`len`, `mtime_ns`, plus `ctime_ns` and `ino` on Unix).
///
/// `--no-renames` turns every rename/copy (even when `status.renames=copies` is configured) into
/// plain delete + add records, so each `-z` record is exactly `XY<space>path` with no look-ahead.
/// When the status output holds more than `max_entries` records, bails out cleanly with `None`
/// before statting thousands of files.
async fn status_entries_bounded(
    top: &Path,
    budget: Duration,
    max_entries: usize,
) -> Option<Vec<Entry>> {
    let out = git_with_timeout(
        top,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ],
        budget,
    )
    .await?;
    let top_owned = top.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut entries = Vec::new();
        for record in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            if entries.len() >= max_entries {
                tracing::debug!(
                    max_entries,
                    "run_command write-overlay snapshot skipped: dirty entry count exceeded bound"
                );
                return None;
            }
            // `XY` + one space + at least a one-byte path.
            if record.len() < 4 {
                return None;
            }
            let status = String::from_utf8_lossy(&record[..2]).into_owned();
            let path = String::from_utf8_lossy(&record[3..]).into_owned();
            let stat = stat_path(&top_owned, &path);
            entries.push(Entry { status, path, stat });
        }
        Some(entries)
    })
    .await
    .ok()?
}

/// Compute the repo-relative paths whose on-disk working-tree state changed between `before` and
/// `after`:
/// - paths newly appearing in `after` whose on-disk inode change timestamp (`ctime` on Unix,
///   `mtime` off Unix) is `>= started_ns - COARSE_CLOCK_TOLERANCE_NS`, OR whose stat is `None`
///   (a clean tracked file was deleted, leaving no inode to stat — note the inherent ambiguity
///   that both an unattributed peer deletion mid-command and a `git reset --soft HEAD~1` / mixed
///   reset undoing a commit that deleted a file make the path newly appear with `stat: None`,
///   indistinguishable from a real `rm` without inspecting git history, so it is recorded),
/// - paths present in `before` whose on-disk [`FileStat`] changed (including vanishing from disk
///   on delete, or reverting on disk via `git checkout -- <f>` / `git reset --hard`).
///
/// Git index-only transitions (` M` -> `M ` on `git add`, `git reset --soft HEAD~1`,
/// `git reset HEAD~1`, `git rm --cached`), `.gitignore` rule removals revealing untouched files,
/// and commits (including a peer committing its own dirty file mid-command) leave on-disk state
/// untouched and are deliberately ignored so peer files are never credited. Clean-tree `HEAD`
/// moves are also intentionally not diffed for the same shared-checkout reason.
fn diff_changed_paths_with(
    before: &[Entry],
    after: &[Entry],
    started_ns: i128,
    mut stat_on_disk: impl FnMut(&str) -> Option<FileStat>,
) -> Vec<String> {
    let before_map: BTreeMap<&str, &Entry> = before.iter().map(|e| (e.path.as_str(), e)).collect();
    let after_map: BTreeMap<&str, &Entry> = after.iter().map(|e| (e.path.as_str(), e)).collect();
    let fresh_cutoff_ns = started_ns.saturating_sub(COARSE_CLOCK_TOLERANCE_NS);

    let mut changed = BTreeSet::new();
    for (path, after_entry) in &after_map {
        match before_map.get(path) {
            None => {
                // Only credit newly appearing paths that were actually touched on disk during this
                // command (or deleted from disk, where no inode remains to stat).
                let touched = match after_entry.stat {
                    Some(stat) => stat.change_ns() >= fresh_cutoff_ns,
                    None => true,
                };
                if touched {
                    changed.insert((*path).to_owned());
                }
            }
            Some(before_entry) => {
                // Ignore status-letter-only changes (e.g. ` M` -> `M ` on `git add`); require an
                // actual on-disk stat change.
                if before_entry.stat != after_entry.stat {
                    changed.insert((*path).to_owned());
                }
            }
        }
    }
    for (path, before_entry) in &before_map {
        if !after_map.contains_key(path) {
            // A path that vanished from `git status` may have been committed (untouched on disk)
            // OR deleted/reverted on disk. Re-stat it on disk: record only if its stat changed.
            if stat_on_disk(path) != before_entry.stat {
                changed.insert((*path).to_owned());
            }
        }
    }
    if changed.len() > MAX_OVERLAY_SHELL_EDITS {
        tracing::debug!(
            total = changed.len(),
            cap = MAX_OVERLAY_SHELL_EDITS,
            "run_command write-overlay changed path list truncated to cap"
        );
    }
    changed.into_iter().take(MAX_OVERLAY_SHELL_EDITS).collect()
}

fn diff_changed_paths(
    top: &Path,
    before: &[Entry],
    after: &[Entry],
    started_ns: i128,
) -> Vec<String> {
    diff_changed_paths_with(before, after, started_ns, |rel| stat_path(top, rel))
}

/// Resolve the git checkout root of a command in pure Rust (avoiding a `git rev-parse`
/// subprocess on every default command), following explicit `cwd` and resolvable leading `cd`
/// prefixes so commands targeting a linked worktree (e.g. `.worktrees/<name>`) snapshot that
/// worktree instead of the parent checkout.
///
/// Returns `None` when a leading `cd` cannot be resolved (`cd ..`, `cd ~/x`, `cd $VAR`, `cd -`),
/// when the target directory does not exist, or when it is outside any git checkout — skipping
/// write-overlay observation rather than snapshotting the wrong checkout.
fn write_toplevel(
    root: &Path,
    cwd_param: Option<&str>,
    effective_command: &str,
) -> Option<PathBuf> {
    let work_dir = match cwd_param {
        Some(rel) => {
            let candidate = root.join(rel);
            if !candidate.is_dir() {
                return None;
            }
            candidate
        }
        None => root.to_path_buf(),
    };
    let target_dir = crate::util::path_security::opening_dir(effective_command, &work_dir)?;
    if !target_dir.is_dir() {
        return None;
    }
    let canon_target = std::fs::canonicalize(&target_dir).unwrap_or(target_dir);
    if canon_target.components().any(|c| c.as_os_str() == ".git") {
        return None;
    }
    let git_root = crate::librarian::current_project::lookup_git_root(&canon_target)?;
    Some(std::fs::canonicalize(&git_root).unwrap_or(git_root))
}

/// Take the "before" snapshot when the call is one that [`may_observe`] admits and has a session,
/// else `None`.
///
/// Every failure is `None`, never an error: the observation is a side channel and must not
/// be able to fail, or noticeably delay, the command it describes.
///
/// An `@ack_*` replay runs a command held by the dangerous-command gate, and is observed like any
/// other call. Two replays are not observed: an unknown or expired handle (it runs nothing), and a
/// held command stored with `run_in_background`, which replays in the background whatever the
/// replay's own input says — so "unchanged" would be a false reassurance there too.
pub(super) async fn begin(input: &Value, ctx: &ToolContext) -> Option<Observation> {
    if !may_observe(input) {
        return None;
    }
    let command = input["command"].as_str()?;
    let (effective_command, cwd_param) =
        if crate::tools::output_buffer::looks_like_ack_handle(command) {
            let held = ctx.output_buffer.get_dangerous(command)?;
            if held.run_in_background {
                return None;
            }
            (held.command, held.cwd)
        } else {
            (command.to_owned(), input["cwd"].as_str().map(str::to_owned))
        };
    let session_id = ctx
        .caller_session_for_overlay()
        .filter(|s| !s.trim().is_empty() && s != "anonymous")?;
    let root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await
        .ok()?;
    let top = write_toplevel(&root, cwd_param.as_deref(), &effective_command)?;
    let started_at = chrono::Utc::now().timestamp();
    let started_ns = now_unix_ns();
    let before =
        status_entries_bounded(&top, OVERLAY_SNAPSHOT_TIMEOUT, MAX_OVERLAY_STATUS_ENTRIES).await?;
    Some(Observation {
        top,
        session_id,
        started_at,
        started_ns,
        before,
    })
}

impl Observation {
    /// Take the "after" snapshot, record the changed paths in `overlay_edit`, and tell
    /// `usage::observed` whether there were any. Records nothing when the snapshot fails.
    pub(super) async fn finish(self) {
        let Some(after) = status_entries_bounded(
            &self.top,
            OVERLAY_SNAPSHOT_TIMEOUT,
            MAX_OVERLAY_STATUS_ENTRIES,
        )
        .await
        else {
            return;
        };
        let changed = tokio::task::spawn_blocking(move || {
            let changed = diff_changed_paths(&self.top, &self.before, &after, self.started_ns);
            if changed.is_empty() {
                return false;
            }
            crate::librarian::kg::overlay::record_observed_edits_for_checkout(
                &self.top,
                &changed,
                "run_command",
                Some(&self.session_id),
                Some(self.started_at),
            );
            true
        })
        .await;
        // The sink is a task-local: it is written here, not in the blocking closure above.
        if let Ok(changed) = changed {
            crate::usage::observed::record(changed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    fn git_sync(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git must be installed to run these tests");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A committed one-file repo with `.gitignore` covering `ignored/`.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        git_sync(p, &["init", "-q"]);
        git_sync(p, &["config", "user.email", "t@example.invalid"]);
        git_sync(p, &["config", "user.name", "t"]);
        git_sync(p, &["config", "commit.gpgsign", "false"]);
        // `.codescout/` is ignored as in a real project: `Agent::new` and the usage
        // recorder write there, and an unignored copy would read as a tree change.
        std::fs::write(p.join(".gitignore"), "ignored/\n.codescout/\n").unwrap();
        std::fs::write(p.join("tracked.txt"), "one\n").unwrap();
        git_sync(p, &["add", "."]);
        git_sync(p, &["commit", "-q", "-m", "init"]);
        dir
    }

    #[test]
    fn a_foreground_command_that_names_no_buffer_may_be_observed() {
        for input in [
            json!({"command": "ls"}),
            json!({"command": "ls", "effect": "write"}),
            json!({"command": "ls", "effect": "bogus"}),
            // An ack replay runs the held command, so it is a candidate; `begin` decides.
            json!({"command": "@ack_0123abcd"}),
        ] {
            assert!(may_observe(&input), "{input}");
        }
        for input in [
            json!({"command": "sleep 1", "run_in_background": true}),
            json!({"command": "grep ERROR @cmd_0123abcd"}),
            json!({"command": "sleep 1", "effect": "read"}),
            json!({}),
        ] {
            assert!(!may_observe(&input), "{input}");
        }
    }

    async fn ctx_for(root: &Path) -> ToolContext {
        let agent = crate::agent::Agent::new(Some(root.to_path_buf()))
            .await
            .unwrap();
        ToolContext {
            agent,
            lsp: crate::lsp::LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        }
    }

    /// Drive `RunCommand::call` for real inside the sink's scope and return what the
    /// sink ended with. `None` = nothing observed.
    async fn observed_by_a_real_call(root: &Path, input: Value) -> Option<bool> {
        use crate::tools::Tool;
        let ctx = ctx_with_session(root, "sess-observed").await;
        crate::usage::observed::OBSERVED_SINK
            .scope(RefCell::new(None), async {
                let _ = super::super::RunCommand.call(input, &ctx).await;
                crate::usage::observed::OBSERVED_SINK.with(|s| *s.borrow())
            })
            .await
    }

    /// End to end through the real tool: the command itself writes the file. Paired with
    /// the unchanged case below so neither passes on a constant.
    #[tokio::test]
    async fn a_command_that_writes_is_observed_as_changed() {
        let dir = repo();
        let seen = observed_by_a_real_call(
            dir.path(),
            json!({"command": "echo surprise > surprise.txt"}),
        )
        .await;
        assert_eq!(seen, Some(true));
    }

    #[tokio::test]
    async fn a_command_that_only_reads_is_observed_as_unchanged() {
        let dir = repo();
        let seen = observed_by_a_real_call(dir.path(), json!({"command": "cat tracked.txt"})).await;
        assert_eq!(seen, Some(false));
    }

    /// The documented blind spots, pinned so that they cannot change without the module header: a
    /// gitignored write, and a checkout that moves HEAD on a clean tree.
    #[tokio::test]
    async fn a_gitignored_write_and_a_clean_tree_checkout_read_as_unchanged() {
        let dir = repo();
        let p = dir.path();
        let seen = observed_by_a_real_call(
            p,
            json!({"command": "mkdir -p ignored && echo x > ignored/out.bin"}),
        )
        .await;
        assert!(p.join("ignored/out.bin").exists(), "premise: it wrote");
        assert_eq!(seen, Some(false));

        git_sync(p, &["checkout", "-q", "-b", "other"]);
        std::fs::write(p.join("tracked.txt"), "other\n").unwrap();
        git_sync(p, &["commit", "-q", "-am", "other"]);
        git_sync(p, &["checkout", "-q", "-"]);
        let seen = observed_by_a_real_call(p, json!({"command": "git checkout -q other"})).await;
        assert_eq!(
            // Git for Windows checks out with CRLF (`core.autocrlf`): compare the content.
            std::fs::read_to_string(p.join("tracked.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "other\n",
            "premise: the checkout ran"
        );
        assert_eq!(seen, Some(false));
    }

    #[tokio::test]
    async fn a_background_command_is_never_observed() {
        let dir = repo();
        let seen = observed_by_a_real_call(
            dir.path(),
            json!({"command": "cat tracked.txt", "run_in_background": true}),
        )
        .await;
        assert_eq!(seen, None);
    }

    /// A project that is not a git checkout must neither fail the command nor record a
    /// guess. The ceiling keeps git from finding a repo above the tempdir.
    #[tokio::test]
    async fn a_command_in_a_non_git_project_runs_and_observes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        if write_toplevel(dir.path(), None, "cat f.txt").is_some() {
            return; // ambient $TMPDIR is inside a repo; the premise does not hold
        }
        std::fs::write(dir.path().join("f.txt"), "x").unwrap();
        use crate::tools::Tool;
        let ctx = ctx_with_session(dir.path(), "sess-no-git").await;
        let (result, seen) = crate::usage::observed::OBSERVED_SINK
            .scope(RefCell::new(None), async {
                let r = super::super::RunCommand
                    .call(json!({"command": "cat f.txt"}), &ctx)
                    .await;
                (
                    r,
                    crate::usage::observed::OBSERVED_SINK.with(|s| *s.borrow()),
                )
            })
            .await;
        let out = result.expect("the command must still run");
        assert!(
            out.to_string().contains('x'),
            "command output must come through: {out}"
        );
        assert_eq!(seen, None);
    }

    /// A wedged child is abandoned at the budget and does not hold the call: `sleep 30`
    /// against a 100 ms budget must return `None` in well under the 30 s it would take.
    /// The paired positive keeps "returns None" from being what any failure looks like.
    #[tokio::test]
    async fn a_process_that_outlives_its_budget_yields_nothing_promptly() {
        let started = std::time::Instant::now();
        let mut slow = tokio::process::Command::new("sleep");
        slow.arg("30");
        assert!(output_within(slow, Duration::from_millis(100))
            .await
            .is_none());
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the budget did not bound the wait: {:?}",
            started.elapsed()
        );

        let mut quick = tokio::process::Command::new("echo");
        quick.arg("hi");
        assert_eq!(
            output_within(quick, Duration::from_secs(10)).await,
            Some(b"hi\n".to_vec()),
            "a process inside its budget must still deliver its output"
        );
    }

    /// The claim `git_with_timeout`'s doc makes: an observation must not rewrite `.git/index`.
    /// Setup makes a tracked file stat-dirty WITHOUT changing its content (a later mtime),
    /// which is exactly the state in which `git status` would refresh and rewrite the index
    /// unless told not to. The index's mtime is first pinned into the past so the
    /// comparison does not depend on the filesystem's clock granularity.
    #[tokio::test]
    async fn a_snapshot_never_rewrites_the_index_it_is_observing() {
        let dir = repo();
        let index = dir.path().join(".git/index");
        let past = std::time::SystemTime::now() - Duration::from_secs(1000);
        std::fs::File::options()
            .write(true)
            .open(&index)
            .unwrap()
            .set_modified(past)
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(dir.path().join("tracked.txt"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        let before = std::fs::metadata(&index).unwrap().modified().unwrap();

        let snapshot = status_entries_bounded(
            dir.path(),
            OVERLAY_SNAPSHOT_TIMEOUT,
            MAX_OVERLAY_STATUS_ENTRIES,
        )
        .await;
        assert!(snapshot.is_some(), "premise: the snapshot was taken");

        assert_eq!(
            std::fs::metadata(&index).unwrap().modified().unwrap(),
            before,
            "`git status` refreshed and rewrote the index; GIT_OPTIONAL_LOCKS=0 is not in effect"
        );
    }

    /// A refused call ran no command, so it records no observation: `Err` must not become
    /// "observed, unchanged". The call is a FOREGROUND one (a background one takes no snapshot, so
    /// `seen == None` would hold whatever the refusal path did): an unbounded `rg` piped through a
    /// trimmer into `cat`, which is no terminal filter, so no capture can be kept and the IL-3 gate
    /// refuses it AFTER the before-snapshot is taken. That is the path that needs this guard.
    #[tokio::test]
    async fn a_refused_call_records_no_observation() {
        let dir = repo();
        let ctx = ctx_with_session(dir.path(), "sess-refused").await;
        use crate::tools::Tool;
        let (result, seen) = crate::usage::observed::OBSERVED_SINK
            .scope(RefCell::new(None), async {
                let r = super::super::RunCommand
                    .call(json!({"command": "rg needle . | grep x | cat"}), &ctx)
                    .await;
                (
                    r,
                    crate::usage::observed::OBSERVED_SINK.with(|s| *s.borrow()),
                )
            })
            .await;
        assert!(result.is_err(), "premise: the IL-3 gate must refuse this");
        assert_eq!(seen, None);
    }

    /// An "after" snapshot that cannot be taken records nothing rather than a guess.
    #[tokio::test]
    async fn a_failed_after_snapshot_records_nothing() {
        let gone = tempfile::tempdir().unwrap();
        let top = gone.path().to_path_buf();
        drop(gone); // the directory no longer exists, so `git status` cannot run in it
        let seen = crate::usage::observed::OBSERVED_SINK
            .scope(RefCell::new(None), async {
                Observation {
                    top,
                    session_id: "sess-gone".to_owned(),
                    started_at: 0,
                    started_ns: 0,
                    before: Vec::new(),
                }
                .finish()
                .await;
                crate::usage::observed::OBSERVED_SINK.with(|s| *s.borrow())
            })
            .await;
        assert_eq!(seen, None);
    }

    /// Add `victim/gone.txt` to the repo's history, so `rm -rf victim` is a tracked change.
    fn commit_victim(p: &Path) {
        std::fs::create_dir_all(p.join("victim")).unwrap();
        std::fs::write(p.join("victim/gone.txt"), "x").unwrap();
        git_sync(p, &["add", "."]);
        git_sync(p, &["commit", "-q", "-m", "victim"]);
    }

    /// One `RunCommand::call` against `ctx`, returning its result and what the sink ended
    /// with. The context is shared across calls so an `@ack_*` handle survives to its replay.
    async fn call_in(ctx: &ToolContext, input: Value) -> (anyhow::Result<Value>, Option<bool>) {
        use crate::tools::Tool;
        crate::usage::observed::OBSERVED_SINK
            .scope(RefCell::new(None), async {
                let r = super::super::RunCommand.call(input, ctx).await;
                (
                    r,
                    crate::usage::observed::OBSERVED_SINK.with(|s| *s.borrow()),
                )
            })
            .await
    }

    /// A dangerous command is HELD for acknowledgement and runs nothing, so it
    /// must not be recorded as "observed, unchanged" (`0`) — it was not observed at all. The
    /// tree check pairs it: the victim is still there, which is why `Some(false)` would have
    /// been a claim about a command that never ran.
    #[tokio::test]
    async fn a_command_held_for_acknowledgement_records_no_observation() {
        let dir = repo();
        commit_victim(dir.path());
        let ctx = ctx_with_session(dir.path(), "sess-held").await;
        let (result, seen) = call_in(&ctx, json!({"command": "rm -rf victim"})).await;
        let out = result.unwrap();
        assert!(
            out.get("pending_ack").is_some(),
            "premise: the dangerous-command gate must hold this, got {out}"
        );
        assert!(dir.path().join("victim/gone.txt").exists());
        assert_eq!(seen, None);
    }

    /// A held command stored with `run_in_background` replays in the background even though
    /// the replay's own input says nothing, so "unchanged" would be a false reassurance there
    /// too: not observed.
    #[tokio::test]
    async fn an_ack_replay_of_a_background_command_is_not_observed() {
        let dir = repo();
        commit_victim(dir.path());
        let ctx = ctx_with_session(dir.path(), "sess-ack-background").await;
        let (held, _) = call_in(
            &ctx,
            json!({"command": "rm -rf victim", "run_in_background": true}),
        )
        .await;
        let handle = held.unwrap()["pending_ack"].as_str().unwrap().to_string();
        let (result, seen) = call_in(&ctx, json!({"command": handle})).await;
        result.unwrap();
        assert_eq!(seen, None);
    }

    async fn ctx_with_session(root: &Path, session_id: &str) -> ToolContext {
        let mut ctx = ctx_for(root).await;
        ctx.guide_hints_emitted = std::sync::Arc::new(parking_lot::Mutex::new(
            crate::tools::guide_ledger::GuideLedger::load(session_id, None),
        ));
        ctx
    }

    fn peer_overlay_ctx() -> crate::librarian::kg::overlay::OverlayContext {
        crate::librarian::kg::overlay::OverlayContext::new(
            None,
            Some("sess-peer-observer".to_owned()),
            std::sync::Arc::new(|_| crate::librarian::kg::overlay::OverlayLiveness::Live),
            chrono::Utc::now().timestamp(),
        )
    }

    fn fstat(len: u64, mtime_ns: i128, ctime_ns: i128, ino: u64) -> FileStat {
        #[cfg(unix)]
        {
            FileStat {
                len,
                mtime_ns,
                ctime_ns,
                ino,
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (ctime_ns, ino);
            FileStat { len, mtime_ns }
        }
    }

    #[test]
    fn diff_changed_paths_isolates_on_disk_changes_ignores_index_ops_and_caps_deterministically() {
        let started_ns: i128 = 5_000_000_000;
        let old_ns: i128 = started_ns - COARSE_CLOCK_TOLERANCE_NS - 5_000_000;
        let fresh_ns: i128 = started_ns + 1_000_000;
        let within_coarse_ns: i128 = started_ns - 5_000_000;

        let before = vec![
            Entry {
                status: " M".into(),
                path: "peer_dirty.rs".into(),
                stat: Some(fstat(100, old_ns, old_ns, 1)),
            },
            Entry {
                status: " M".into(),
                path: "rewritten.rs".into(),
                stat: Some(fstat(50, old_ns, old_ns, 2)),
            },
            Entry {
                status: " M".into(),
                path: "staged_untouched.rs".into(),
                stat: Some(fstat(40, old_ns, old_ns, 3)),
            },
            Entry {
                status: " M".into(),
                path: "peer_committed.rs".into(),
                stat: Some(fstat(30, old_ns, old_ns, 4)),
            },
            Entry {
                status: " D".into(),
                path: "peer_committed_delete.rs".into(),
                stat: None,
            },
            Entry {
                status: " M".into(),
                path: "reverted_on_disk.rs".into(),
                stat: Some(fstat(25, old_ns, old_ns, 5)),
            },
            Entry {
                status: "??".into(),
                path: "removed_untracked.rs".into(),
                stat: Some(fstat(10, old_ns, old_ns, 6)),
            },
        ];
        let after = vec![
            Entry {
                status: " M".into(),
                path: "peer_dirty.rs".into(),
                stat: Some(fstat(100, old_ns, old_ns, 1)),
            },
            Entry {
                status: " M".into(),
                path: "rewritten.rs".into(),
                stat: Some(fstat(50, fresh_ns, fresh_ns, 2)),
            },
            Entry {
                status: "M ".into(),
                path: "staged_untouched.rs".into(),
                stat: Some(fstat(40, old_ns, old_ns, 3)),
            },
            Entry {
                status: "??".into(),
                path: "created.rs".into(),
                stat: Some(fstat(12, fresh_ns, fresh_ns, 7)),
            },
            // Coarse-clock lag (5 ms before `started_ns`, within 20 ms tolerance) still counts.
            Entry {
                status: "??".into(),
                path: "coarse_clock_created.rs".into(),
                stat: Some(fstat(12, within_coarse_ns, within_coarse_ns, 8)),
            },
            // Newly appearing in `after` from `git reset --soft HEAD~1` / `git rm --cached` /
            // un-ignoring an old file: inode change timestamp is strictly older than
            // `started_ns - COARSE_CLOCK_TOLERANCE_NS` -> NOT recorded!
            Entry {
                status: "M ".into(),
                path: "reset_untouched.rs".into(),
                stat: Some(fstat(99, old_ns, old_ns, 9)),
            },
            Entry {
                status: " D".into(),
                path: "deleted_tracked.rs".into(),
                stat: None,
            },
        ];

        // On-disk stat for paths that vanished from `after`:
        // - `peer_committed.rs`: still on disk with exact same stat -> NOT recorded
        // - `peer_committed_delete.rs`: still absent (`None == None`) -> NOT recorded
        // - `reverted_on_disk.rs`: restored on disk with different stat -> RECORDED
        // - `removed_untracked.rs`: deleted from disk (`None != Some`) -> RECORDED
        let disk = |path: &str| match path {
            "peer_committed.rs" => Some(fstat(30, old_ns, old_ns, 4)),
            "peer_committed_delete.rs" => None,
            "reverted_on_disk.rs" => Some(fstat(20, fresh_ns, fresh_ns, 5)),
            "removed_untracked.rs" => None,
            other => panic!("unexpected re-stat for {other}"),
        };

        assert_eq!(
            diff_changed_paths_with(&before, &after, started_ns, disk),
            vec![
                "coarse_clock_created.rs".to_owned(),
                "created.rs".to_owned(),
                "deleted_tracked.rs".to_owned(),
                "removed_untracked.rs".to_owned(),
                "reverted_on_disk.rs".to_owned(),
                "rewritten.rs".to_owned(),
            ]
        );

        let many: Vec<Entry> = (0..(MAX_OVERLAY_SHELL_EDITS + 25))
            .rev()
            .map(|i| Entry {
                status: "??".into(),
                path: format!("f_{i:04}.txt"),
                stat: Some(fstat(1, fresh_ns, fresh_ns, i as u64 + 100)),
            })
            .collect();
        let capped = diff_changed_paths_with(&[], &many, started_ns, |_| None);
        assert_eq!(capped.len(), MAX_OVERLAY_SHELL_EDITS);
        assert_eq!(capped.first().map(String::as_str), Some("f_0000.txt"));
        assert_eq!(
            capped.last().map(String::as_str),
            Some(format!("f_{:04}.txt", MAX_OVERLAY_SHELL_EDITS - 1).as_str())
        );
    }

    /// A `run_command` that creates, modifies, and deletes files records ONLY the
    /// newly changed paths in `overlay_edit`, and never attributes pre-existing dirty files left
    /// by another session in the same shared checkout.
    #[tokio::test]
    async fn write_run_command_records_only_newly_changed_paths_and_skips_peer_dirty_files() {
        let dir = repo();
        let p = dir.path();
        std::fs::write(p.join("peer_dirty.txt"), "initial\n").unwrap();
        std::fs::write(p.join("shared_dirty.txt"), "initial\n").unwrap();
        std::fs::write(p.join("to_delete.txt"), "bye\n").unwrap();
        git_sync(
            p,
            &["add", "peer_dirty.txt", "shared_dirty.txt", "to_delete.txt"],
        );
        git_sync(p, &["commit", "-q", "-m", "add files"]);

        // Pre-existing dirty state left before this command runs.
        std::fs::write(p.join("peer_dirty.txt"), "peer edit\n").unwrap();
        std::fs::write(p.join("shared_dirty.txt"), "already dirty\n").unwrap();
        std::fs::write(p.join("peer_untracked.txt"), "peer new\n").unwrap();

        let ctx = ctx_with_session(p, "sess-shell-writer").await;
        let (result, observed) = call_in(
            &ctx,
            json!({
                "command": "mkdir -p sub && echo new > sub/created.txt && echo mod >> tracked.txt && echo more >> shared_dirty.txt && rm to_delete.txt"
            }),
        )
        .await;
        result.unwrap();
        assert_eq!(observed, Some(true));

        let peer_ctx = peer_overlay_ctx();
        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_ctx);
        let mut got: Vec<(String, String, String, String)> = edits
            .into_iter()
            .map(|e| (e.session_id, e.rel_path, e.symbol, e.tool_name))
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![
                (
                    "sess-shell-writer".to_owned(),
                    "shared_dirty.txt".to_owned(),
                    "".to_owned(),
                    "run_command".to_owned(),
                ),
                (
                    "sess-shell-writer".to_owned(),
                    "sub/created.txt".to_owned(),
                    "".to_owned(),
                    "run_command".to_owned(),
                ),
                (
                    "sess-shell-writer".to_owned(),
                    "to_delete.txt".to_owned(),
                    "".to_owned(),
                    "run_command".to_owned(),
                ),
                (
                    "sess-shell-writer".to_owned(),
                    "tracked.txt".to_owned(),
                    "".to_owned(),
                    "run_command".to_owned(),
                ),
            ]
        );

        let hits = crate::librarian::kg::overlay::query_peer_activity_readonly(
            p,
            &crate::librarian::kg::overlay::PeerActivityQuery {
                self_key: "",
                anchors: &["sub/created.txt".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].kind, "edit");
        assert!(
            hits[0].why.contains("changed during run_command"),
            "{hits:?}"
        );
    }

    /// Staging (`git add -A`) or committing (including a peer committing its own dirty file
    /// mid-command) leaves the file's on-disk [`FileStat`] (`len`, `mtime_ns`, and on Unix
    /// `ctime_ns` + `ino`) untouched and must NOT record an `overlay_edit` row for it.
    #[tokio::test]
    async fn git_add_and_commit_of_untouched_peer_dirty_file_does_not_record_overlay_edit() {
        let dir = repo();
        let p = dir.path();
        std::fs::write(p.join("peer_dirty.txt"), "initial\n").unwrap();
        git_sync(p, &["add", "peer_dirty.txt"]);
        git_sync(p, &["commit", "-q", "-m", "add peer file"]);

        // Peer leaves `peer_dirty.txt` modified on disk before our commands run.
        std::fs::write(p.join("peer_dirty.txt"), "peer edit\n").unwrap();

        let ctx = ctx_with_session(p, "sess-git-ops").await;
        call_in(&ctx, json!({ "command": "git add -A" }))
            .await
            .0
            .unwrap();
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "`git add -A` must not credit untouched peer dirty files"
        );

        // Committing the staged peer file makes it vanish from `git status` while keeping its
        // exact on-disk stat unchanged.
        call_in(&ctx, json!({ "command": "git commit -q -m 'peer commit'" }))
            .await
            .0
            .unwrap();
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "committing an untouched dirty file must not record an overlay_edit row"
        );

        // Positive control: a real file write in the same repo & session DOES record a row,
        // proving the negative assertions above did not pass from a timeout or misconfiguration.
        call_in(&ctx, json!({ "command": "echo real > control.txt" }))
            .await
            .0
            .unwrap();
        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let paths: Vec<String> = edits.into_iter().map(|e| e.rel_path).collect();
        assert_eq!(paths, vec!["control.txt".to_owned()]);
    }

    /// `git reset --soft HEAD~1`, `git reset HEAD~1` (mixed), and `git rm --cached` cause
    /// previously clean tracked files to newly appear in `git status` without touching them on
    /// disk; none of those untouched files may be credited in `overlay_edit`.
    #[tokio::test]
    async fn git_reset_and_rm_cached_of_untouched_files_do_not_record_overlay_edit() {
        let dir = repo();
        let p = dir.path();
        std::fs::write(p.join("committed_a.txt"), "a\n").unwrap();
        std::fs::write(p.join("committed_b.txt"), "b\n").unwrap();
        git_sync(p, &["add", "committed_a.txt", "committed_b.txt"]);
        git_sync(p, &["commit", "-q", "-m", "second commit"]);

        // Wait past `COARSE_CLOCK_TOLERANCE_NS` (20 ms) so the committed files' `ctime`/`mtime`
        // are strictly older than `started_ns - 20 ms`.
        tokio::time::sleep(Duration::from_millis(50)).await;

        let ctx = ctx_with_session(p, "sess-git-reset").await;

        // 1. `git reset --soft HEAD~1`: both files newly appear as `A ` with untouched inodes.
        call_in(&ctx, json!({ "command": "git reset --soft HEAD~1" }))
            .await
            .0
            .unwrap();
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "`git reset --soft HEAD~1` must not credit untouched files"
        );

        // Re-commit, wait past tolerance, then test mixed `git reset HEAD~1`.
        git_sync(p, &["commit", "-q", "-m", "recommit"]);
        tokio::time::sleep(Duration::from_millis(50)).await;

        // 2. `git reset HEAD~1` (mixed): files newly appear as `??` with untouched inodes.
        call_in(&ctx, json!({ "command": "git reset HEAD~1" }))
            .await
            .0
            .unwrap();
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "`git reset HEAD~1` must not credit untouched files"
        );

        // Re-commit, wait past tolerance, then test `git rm --cached`.
        git_sync(p, &["add", "committed_a.txt", "committed_b.txt"]);
        git_sync(p, &["commit", "-q", "-m", "recommit 2"]);
        tokio::time::sleep(Duration::from_millis(50)).await;

        // 3. `git rm --cached committed_a.txt`: newly appears as `D ` / `??` without touching disk.
        call_in(
            &ctx,
            json!({ "command": "git rm -q --cached committed_a.txt" }),
        )
        .await
        .0
        .unwrap();
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "`git rm --cached` must not credit an untouched file"
        );

        // Positive control: writing a file in the same session still records cleanly.
        call_in(&ctx, json!({ "command": "echo fresh > fresh_write.txt" }))
            .await
            .0
            .unwrap();
        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let paths: Vec<String> = edits.into_iter().map(|e| e.rel_path).collect();
        assert_eq!(paths, vec!["fresh_write.txt".to_owned()]);
    }

    /// Reverting a dirty tracked file (`git checkout --`) or deleting a dirty/untracked file
    /// (`rm`) DOES change disk state and MUST record `overlay_edit` rows.
    #[tokio::test]
    async fn git_checkout_revert_and_rm_of_dirty_file_records_overlay_edit() {
        let dir = repo();
        let p = dir.path();
        std::fs::write(p.join("revert_me.txt"), "original\n").unwrap();
        git_sync(p, &["add", "revert_me.txt"]);
        git_sync(p, &["commit", "-q", "-m", "add revert_me"]);

        // Make `revert_me.txt` dirty with a different length, and plant an untracked file.
        std::fs::write(p.join("revert_me.txt"), "dirty longer content\n").unwrap();
        std::fs::write(p.join("remove_me.txt"), "temp\n").unwrap();

        let ctx = ctx_with_session(p, "sess-revert-rm").await;
        call_in(
            &ctx,
            json!({ "command": "git checkout -- revert_me.txt && rm remove_me.txt" }),
        )
        .await
        .0
        .unwrap();

        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let mut paths: Vec<String> = edits.into_iter().map(|e| e.rel_path).collect();
        paths.sort();
        assert_eq!(
            paths,
            vec!["remove_me.txt".to_owned(), "revert_me.txt".to_owned()]
        );
    }

    /// An unresolvable leading `cd` (`cd ..`, `cd ~/...`, `cd $VAR`, `cd -`) skips write-overlay
    /// observation rather than falling back to the original checkout root.
    #[tokio::test]
    async fn unresolvable_leading_cd_skips_write_overlay_observation() {
        let dir = repo();
        let p = dir.path();
        for cmd in [
            "cd .. && touch x",
            "cd ~/other && touch x",
            "cd \"$DIR\" && touch x",
            "cd - && touch x",
        ] {
            assert_eq!(
                write_toplevel(p, None, cmd),
                None,
                "unresolvable cd must skip write-overlay: {cmd}"
            );
        }

        let ctx = ctx_with_session(p, "sess-unresolvable-cd").await;
        call_in(
            &ctx,
            json!({ "command": "DIR=. ; cd \"$DIR\" && echo hi > from_var_cd.txt" }),
        )
        .await
        .0
        .unwrap();
        assert!(
            p.join("from_var_cd.txt").exists(),
            "premise: command wrote the file"
        );
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "unresolvable leading `cd` must not snapshot or record into the starting checkout"
        );

        // Positive control: a plain write in the same checkout & session without an unresolvable
        // `cd` DOES record a row, proving the negative check above was not vacuous.
        call_in(&ctx, json!({ "command": "echo ok > plain_write.txt" }))
            .await
            .0
            .unwrap();
        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let paths: Vec<String> = edits.into_iter().map(|e| e.rel_path).collect();
        assert_eq!(paths, vec!["plain_write.txt".to_owned()]);

        // `.git/` internals are also rejected by `write_toplevel`.
        assert_eq!(
            write_toplevel(p, Some(".git"), "touch x"),
            None,
            "cwd inside .git/ must skip write-overlay"
        );
        assert_eq!(
            write_toplevel(p, None, "cd .git/hooks && touch x"),
            None,
            "leading cd into .git/ must skip write-overlay"
        );
    }

    /// Failed write-mode `before` / `after` snapshots and oversized dirty status trees skip
    /// overlay recording cleanly without error.
    #[tokio::test]
    async fn failed_before_after_and_oversized_snapshots_in_write_mode_record_nothing() {
        let dir = repo();
        let p = dir.path();
        std::fs::write(p.join("dirty1.txt"), "1").unwrap();
        std::fs::write(p.join("dirty2.txt"), "2").unwrap();
        assert!(
            status_entries_bounded(p, OVERLAY_SNAPSHOT_TIMEOUT, 1)
                .await
                .is_none(),
            "status snapshot must bail out cleanly when dirty entries exceed max_entries"
        );

        // Failed `before` snapshot on a non-existent directory returns `None`.
        let gone = tempfile::tempdir().unwrap();
        let gone_path = gone.path().to_path_buf();
        drop(gone);
        assert!(
            status_entries_bounded(
                &gone_path,
                OVERLAY_SNAPSHOT_TIMEOUT,
                MAX_OVERLAY_STATUS_ENTRIES
            )
            .await
            .is_none(),
            "failed before snapshot returns None"
        );

        // Positive baseline in the same checkout & session BEFORE corrupting `.git/index`:
        // proves `begin()` and overlay recording work on `p`.
        let ctx = ctx_with_session(p, "sess-after-fail").await;
        call_in(&ctx, json!({ "command": "echo ok > baseline.txt" }))
            .await
            .0
            .unwrap();

        // Non-tautological failed `after` snapshot on a LIVE checkout: `begin()` succeeds on `p`
        // (capturing pre-existing `dirty1.txt` in `before`), then the command modifies already-dirty
        // `dirty1.txt`, creates `after_fail.txt`, AND corrupts `.git/index` so the `after`
        // `git status` genuinely fails on `p`. If `finish()` mistakenly treated a failed `after`
        // snapshot as an empty list instead of returning early, `dirty1.txt` would be re-statted,
        // found changed, and falsely recorded. Only `baseline.txt` may exist in `p`'s overlay.
        call_in(
            &ctx,
            json!({
                "command": "echo more >> dirty1.txt && echo written > after_fail.txt && printf 'corrupt' > .git/index"
            }),
        )
        .await
        .0
        .unwrap();
        assert!(
            p.join("after_fail.txt").exists(),
            "premise: command wrote after_fail.txt before corrupting .git/index"
        );
        assert!(
            status_entries_bounded(p, OVERLAY_SNAPSHOT_TIMEOUT, MAX_OVERLAY_STATUS_ENTRIES)
                .await
                .is_none(),
            "premise: after git status must fail on corrupt .git/index"
        );
        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let paths: Vec<String> = edits.into_iter().map(|e| e.rel_path).collect();
        assert_eq!(
            paths,
            vec!["baseline.txt".to_owned()],
            "failed after snapshot must bail early and record neither dirty1.txt nor after_fail.txt"
        );
    }

    /// The replay is the call that runs the held command, so it is the one that is observed.
    #[tokio::test]
    async fn an_ack_replay_records_the_edits_of_the_command_it_runs() {
        let dir = repo();
        let p = dir.path();
        commit_victim(p);
        let ctx = ctx_with_session(p, "sess-ack-write").await;
        let (held, _) = call_in(&ctx, json!({ "command": "rm -rf victim" })).await;
        let handle = held.unwrap()["pending_ack"].as_str().unwrap().to_string();
        assert!(
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx()).is_empty(),
            "pending_ack must not record before replay"
        );

        let (replayed, observed) = call_in(&ctx, json!({ "command": handle })).await;
        replayed.unwrap();
        assert_eq!(observed, Some(true));

        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(edits[0].session_id, "sess-ack-write");
        assert_eq!(edits[0].rel_path, "victim/gone.txt");
        assert_eq!(edits[0].tool_name, "run_command");
    }

    /// Even with `status.renames=copies` configured in git, `--no-renames` emits plain
    /// `XY<space>path` records so renames/copies parse cleanly and record both paths.
    #[tokio::test]
    async fn status_renames_copies_config_still_parses_cleanly_and_records_edits() {
        let dir = repo();
        let p = dir.path();
        git_sync(p, &["config", "status.renames", "copies"]);

        let ctx = ctx_with_session(p, "sess-copies").await;
        call_in(
            &ctx,
            json!({ "command": "git mv tracked.txt moved.txt && cp moved.txt copied.txt" }),
        )
        .await
        .0
        .unwrap();

        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let mut paths: Vec<String> = edits.into_iter().map(|e| e.rel_path).collect();
        paths.sort();
        assert_eq!(
            paths,
            vec![
                "copied.txt".to_owned(),
                "moved.txt".to_owned(),
                "tracked.txt".to_owned(),
            ]
        );
    }

    /// Running inside a symlinked checkout root canonicalizes cleanly so peer-activity lookups
    /// against the real checkout path match.
    #[cfg(unix)]
    #[tokio::test]
    async fn symlinked_checkout_root_records_and_matches_peer_activity() {
        let dir = repo();
        let link_parent = tempfile::tempdir().unwrap();
        let link = link_parent.path().join("repo-link");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();

        let ctx = ctx_with_session(&link, "sess-symlink-shell").await;
        call_in(&ctx, json!({ "command": "echo hi > sym_written.txt" }))
            .await
            .0
            .unwrap();

        let hits = crate::librarian::kg::overlay::query_peer_activity_readonly(
            dir.path(),
            &crate::librarian::kg::overlay::PeerActivityQuery {
                self_key: "",
                anchors: &["sym_written.txt".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_overlay_ctx(),
        );
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].kind, "edit");
        assert!(
            hits[0].why.contains("changed during run_command"),
            "{hits:?}"
        );
    }

    /// `effect: "read"` is not in the schema and still means "take no snapshot".
    #[tokio::test]
    async fn effect_read_opts_out_of_the_observation() {
        let dir = repo();
        let p = dir.path();
        let ctx = ctx_with_session(p, "sess-opt-out").await;
        let (result, observed) = call_in(
            &ctx,
            json!({"command": "echo sneaky > sneaky.txt", "effect": "read"}),
        )
        .await;
        result.unwrap();
        assert!(p.join("sneaky.txt").exists(), "premise: it wrote");
        assert_eq!(observed, None);
        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        assert!(edits.is_empty(), "{edits:?}");
    }

    /// The worst failure of observing every command: a wait is named for the file that a peer
    /// wrote meanwhile. A write through codescout's own tools stays the peer's. (A peer's shell or
    /// native edit is still named for the waiting session; the module header says so.)
    #[tokio::test]
    async fn a_wait_is_not_named_for_the_file_a_peer_creates_meanwhile() {
        use crate::tools::Tool;
        let dir = repo();
        let p = dir.path();
        let waiting = ctx_with_session(p, "sess-waiting").await;
        let writing = ctx_with_session(p, "sess-writing").await;
        let peer_write = async {
            tokio::time::sleep(Duration::from_millis(700)).await;
            crate::tools::create_file::CreateFile
                .call(json!({"path": "peer.txt", "content": "x\n"}), &writing)
                .await
        };
        let ((waited, _), written) =
            tokio::join!(call_in(&waiting, json!({"command": "sleep 2"})), peer_write);
        waited.unwrap();
        written.unwrap();
        assert!(p.join("peer.txt").exists(), "premise: the peer wrote");
        let owners: Vec<(String, String)> =
            crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx())
                .into_iter()
                .map(|e| (e.session_id, e.rel_path))
                .collect();
        assert_eq!(
            owners,
            vec![("sess-writing".to_owned(), "peer.txt".to_owned())]
        );
    }

    /// A `run_command` that writes a file and then exits non-zero still records the
    /// written file in `overlay_edit`.
    #[tokio::test]
    async fn failing_write_run_command_still_records_written_file() {
        let dir = repo();
        let p = dir.path();
        let ctx = ctx_with_session(p, "sess-shell-fail").await;
        let (result, observed) = call_in(
            &ctx,
            json!({
                "command": "echo partial > partial.txt && exit 1"
            }),
        )
        .await;
        let out = result.unwrap();
        assert_eq!(out["exit_code"], 1, "{out}");
        assert_eq!(observed, Some(true));

        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(edits[0].session_id, "sess-shell-fail");
        assert_eq!(edits[0].rel_path, "partial.txt");
        assert_eq!(edits[0].tool_name, "run_command");
    }

    /// A write command targeting a linked worktree via `cwd` or leading `cd` records into that
    /// worktree's overlay (shared with the main checkout by `checkout_id`), even when
    /// `.worktrees/` is gitignored in the parent checkout.
    #[tokio::test]
    async fn write_run_command_in_linked_worktree_via_cwd_or_cd_records_in_overlay() {
        let dir = repo();
        let p = dir.path();
        std::fs::write(p.join(".gitignore"), "ignored/\n.codescout/\n.worktrees/\n").unwrap();
        git_sync(p, &["add", ".gitignore"]);
        git_sync(p, &["commit", "-q", "-m", "ignore worktrees"]);

        let wt = p.join(".worktrees/wt1");
        git_sync(
            p,
            &["worktree", "add", "-q", "-b", "wt1", wt.to_str().unwrap()],
        );

        let ctx = ctx_with_session(p, "sess-shell-wt").await;
        call_in(
            &ctx,
            json!({
                "command": "echo a > wt_cwd.txt",
                "cwd": ".worktrees/wt1"
            }),
        )
        .await
        .0
        .unwrap();
        call_in(
            &ctx,
            json!({
                "command": "cd .worktrees/wt1 && echo b > wt_cd.txt"
            }),
        )
        .await
        .0
        .unwrap();

        let edits = crate::librarian::kg::overlay::active_edits_readonly(p, &peer_overlay_ctx());
        let mut got: Vec<(String, String)> = edits
            .into_iter()
            .map(|e| (e.rel_path, e.tool_name))
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![
                ("wt_cd.txt".to_owned(), "run_command".to_owned()),
                ("wt_cwd.txt".to_owned(), "run_command".to_owned()),
            ]
        );
    }
}
