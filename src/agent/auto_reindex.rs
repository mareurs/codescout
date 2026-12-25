//! Keeps an existing index in step with the files the write tools change.
//!
//! `Agent::mark_file_dirty_for` hands every written path to `note_dirty_for_reindex`, which
//! starts one timer task per project root. The task waits for a quiet period (no new write for
//! `debounce`), then runs the same project sync as `codescout index`. It takes the dirty set
//! while it runs (see `run_project_sync_with`), so a write that lands mid-run starts a second run.
//!
//! Three gates, cheapest first, and none of them asks the user anything:
//! - `CODESCOUT_NO_AUTO_REINDEX` set to any value switches it off, as `CODESCOUT_NO_BUILD_CHECK`
//!   does for the build check.
//! - It only keeps an index fresh: a root with no `index-state.json` has never been indexed, and
//!   the first index of a directory is a decision for `codescout index` (its scope check can
//!   ask the user).
//! - It stops after a failed sync. The next write starts it again; a broken embedder is not retried
//!   every few seconds.
//!
//! The decisions are plain functions over `AutoReindexState`, tested without a clock or an
//! embedder, as `build_check` does. `debounced_reindex` takes the sync as a parameter for the same
//! reason.

use super::project_sync::{run_project_sync_with, ProjectSyncJob};
use super::{Agent, IndexingState};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// Set to any non-empty value to switch the automatic re-index off.
pub(crate) const DISABLE_ENV: &str = "CODESCOUT_NO_AUTO_REINDEX";

/// How long the files must stay quiet before a sync starts. A refactor that edits ten files
/// then costs one sync, not ten.
const DEBOUNCE_DEFAULT: Duration = Duration::from_secs(5);

/// How many times the task waits for a busy slot (a build already running here, or another
/// process holding the index lock) before it stops. The next write starts it again.
// cap-class: NOT_A_CAP — a retry ceiling: when it is reached the task ends and the files stay dirty, and no caller receives a cut result
const MAX_BUSY_RETRIES: u32 = 12;

/// Resolved configuration: one `from_env`, and tests build the struct literally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AutoReindexEnv {
    pub enabled: bool,
    pub debounce: Duration,
}

impl Default for AutoReindexEnv {
    fn default() -> Self {
        Self {
            enabled: true,
            debounce: DEBOUNCE_DEFAULT,
        }
    }
}

impl AutoReindexEnv {
    pub(crate) fn from_env() -> Self {
        Self {
            enabled: std::env::var_os(DISABLE_ENV).is_none(),
            debounce: DEBOUNCE_DEFAULT,
        }
    }
}

/// What the timer task needs from the project, captured when the first write arrives.
#[derive(Clone)]
pub(crate) struct ReindexTarget {
    pub root: PathBuf,
    pub project_id: String,
    pub ignored_paths: crate::config::project::IgnoredPathsSection,
    /// `security.max_index_bytes`: the size above which the auto re-index leaves a root to `codescout index`.
    pub max_index_bytes: u64,
    pub dirty: Arc<Mutex<HashSet<PathBuf>>>,
}

/// One session's timers: the instant of the last write, per project root. A root with an entry
/// has a running timer task.
#[derive(Default)]
pub(crate) struct AutoReindexState {
    /// Every write seen, counted before any gate, so a wiring test reads no environment.
    pub writes_seen: u64,
    last_write: HashMap<PathBuf, Instant>,
    /// Roots whose index is being built now, the derived vectors after the code included. Each has
    /// its timer in `last_write` too.
    building: HashSet<PathBuf>,
    /// Roots whose scope needs a confirmation that nobody can give here (see
    /// [`scope_needs_confirmation`]): no timer starts for them again in this session, so a huge
    /// tree is walked once, not once per edit.
    refused: HashSet<PathBuf>,
}

impl AutoReindexState {
    /// Whether a timer task runs for `root`.
    #[cfg(test)]
    pub(crate) fn has_timer(&self, root: &Path) -> bool {
        self.last_write.contains_key(root)
    }

    /// Whether the index of a root is being built.
    pub(crate) fn is_building(&self) -> bool {
        !self.building.is_empty()
    }

    /// Whether a root waits for its build.
    pub(crate) fn is_pending(&self) -> bool {
        self.last_write
            .keys()
            .any(|root| !self.building.contains(root))
    }
}

/// The index of one root is being built, until this is dropped.
pub(crate) struct Building {
    slot: Arc<Mutex<AutoReindexState>>,
    root: PathBuf,
}

impl Building {
    pub(crate) fn start(slot: &Arc<Mutex<AutoReindexState>>, root: &Path) -> Self {
        locked(slot).building.insert(root.to_path_buf());
        Self {
            slot: slot.clone(),
            root: root.to_path_buf(),
        }
    }
}

impl Drop for Building {
    fn drop(&mut self) {
        locked(&self.slot).building.remove(&self.root);
    }
}

/// A write under `root` at `now`. True when the caller must start the timer task for `root`.
///
/// `has_index` runs only for the write that would start a timer, so a burst reads
/// `index-state.json` once and not once per file.
pub(crate) fn note_write(
    st: &mut AutoReindexState,
    root: &Path,
    now: Instant,
    env: &AutoReindexEnv,
    has_index: impl FnOnce() -> bool,
) -> bool {
    st.writes_seen += 1;
    if !env.enabled || st.refused.contains(root) {
        return false;
    }
    if let Some(last) = st.last_write.get_mut(root) {
        *last = now;
        return false;
    }
    if !has_index() {
        return false;
    }
    st.last_write.insert(root.to_path_buf(), now);
    true
}

/// How long until the quiet period of `root` ends; `None` when it has ended or no timer runs.
pub(crate) fn quiet_left(
    st: &AutoReindexState,
    root: &Path,
    now: Instant,
    debounce: Duration,
) -> Option<Duration> {
    let due = *st.last_write.get(root)? + debounce;
    due.checked_duration_since(now).filter(|d| !d.is_zero())
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A timer of `root` that ends: the next first write starts a new task.
fn end_timer(slot: &Mutex<AutoReindexState>, root: &Path) {
    locked(slot).last_write.remove(root);
}

/// The scope of `target` when it needs a person's decision before it is indexed (a broad root, or
/// more indexable bytes than `security.max_index_bytes`), else `None`. An unreadable root is not a
/// refusal: the sync reports that itself.
async fn scope_needs_confirmation(
    target: &ReindexTarget,
    ignore_patterns: Vec<String>,
) -> Option<crate::embed::preflight::PreflightInfo> {
    use crate::embed::preflight::{check_index_scope, PreflightVerdict};
    let (root, max) = (target.root.clone(), target.max_index_bytes);
    match tokio::task::spawn_blocking(move || check_index_scope(&root, max, &ignore_patterns)).await
    {
        Ok(Ok(PreflightVerdict::RequiresConfirmation(info))) => Some(info),
        _ => None,
    }
}

/// The timer task of one root. Runs until the dirty set is empty, a sync fails, or the slot stays
/// busy for `MAX_BUSY_RETRIES` waits. Before the first sync it checks the scope against the
/// scope guard: a scope that needs confirmation ends the task for the session, because the sync would
/// embed everything new in it and nobody is here to confirm. `lock_dir` is the test seam of
/// `begin_project_sync`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) async fn debounced_reindex<F, Fut>(
    agent: Agent,
    slot: Arc<Mutex<AutoReindexState>>,
    target: ReindexTarget,
    env: AutoReindexEnv,
    lock_dir: Option<PathBuf>,
    sync: F,
) where
    F: Fn(PathBuf, String, bool, Vec<String>) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<(crate::retrieval::sync::SyncReport, String)>>,
{
    debounced_reindex_with_derived(agent, slot, target, env, lock_dir, sync, |_root| async {
        Ok(())
    })
    .await;
}

/// [`debounced_reindex`] with a best-effort derived-vector sync callback that runs after each
/// successful code sync. A failure in `sync_derived` is logged and never fails the code sync or
/// re-dirties files.
pub(crate) async fn debounced_reindex_with_derived<F, Fut, D, DFut>(
    agent: Agent,
    slot: Arc<Mutex<AutoReindexState>>,
    target: ReindexTarget,
    env: AutoReindexEnv,
    lock_dir: Option<PathBuf>,
    sync: F,
    sync_derived: D,
) where
    F: Fn(PathBuf, String, bool, Vec<String>) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<(crate::retrieval::sync::SyncReport, String)>>,
    D: Fn(PathBuf) -> DFut,
    DFut: std::future::Future<Output = anyhow::Result<()>>,
{
    let mut busy = 0u32;
    let mut index_ignores = None;
    loop {
        // Wait for the quiet period. Every write moves its end, so this can take many rounds.
        loop {
            let wait = {
                let st = locked(&slot);
                quiet_left(&st, &target.root, Instant::now(), env.debounce)
            };
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => break,
            }
        }

        // The timer ends under the same lock that finds the set empty, so a write that lands
        // right after sees no timer and starts a new task.
        {
            let mut st = locked(&slot);
            if locked(&target.dirty).is_empty() {
                st.last_write.remove(&target.root);
                return;
            }
        }

        // The scope is checked once per task, before the first claim of the slot. A scope past
        // the scope guard ends the task and every later timer of this root in this session; the
        // files stay dirty, and `codescout index` builds them.
        let ignore_patterns = if let Some(patterns) = &index_ignores {
            patterns
        } else {
            let patterns = match target.ignored_paths.for_index() {
                Ok(patterns) => patterns,
                Err(e) => {
                    tracing::warn!(
                        root = %target.root.display(),
                        error = %format!("{e:#}"),
                        "auto re-index stopped: could not resolve index ignore patterns"
                    );
                    end_timer(&slot, &target.root);
                    return;
                }
            };
            if let Some(info) = scope_needs_confirmation(&target, patterns.clone()).await {
                tracing::warn!(
                    root = %target.root.display(),
                    file_count = info.file_count,
                    approx_bytes = info.approx_bytes,
                    broad_root = info.suspicious_reason.is_some(),
                    max_index_bytes = target.max_index_bytes,
                    "auto re-index stopped: the project scope is past the scope guard; run codescout index to build it"
                );
                let mut st = locked(&slot);
                st.last_write.remove(&target.root);
                st.refused.insert(target.root.clone());
                return;
            }
            index_ignores.insert(patterns)
        };

        // A slot that is busy (a build here, or another process holding the index lock) is not an
        // error: wait one more quiet period, and give up after a while.
        let claimed = agent
            .begin_project_sync(&target.project_id, lock_dir.as_deref())
            .is_ok();
        if !claimed && !wait_again(&slot, &target.root, &mut busy) {
            return;
        }
        if !claimed {
            continue;
        }

        // To the end of this round: the derived vectors are written after the slot says `Done`.
        let _building = Building::start(&slot, &target.root);
        let job = ProjectSyncJob {
            root: target.root.clone(),
            project_id: target.project_id.clone(),
            force: false,
            ignore_patterns: ignore_patterns.clone(),
            dirty_files: Some(target.dirty.clone()),
        };
        run_project_sync_with(job, agent.indexing.clone(), &sync).await;

        let state_after = {
            let st = locked(&agent.indexing);
            match &*st {
                IndexingState::Failed(_) => Some(true),
                // A lost race on the index lock leaves Idle and gives the files back.
                IndexingState::Idle => Some(false),
                _ => None,
            }
        };
        match state_after {
            Some(true) => {
                end_timer(&slot, &target.root);
                return;
            }
            Some(false) => {
                if !wait_again(&slot, &target.root, &mut busy) {
                    return;
                }
            }
            None => {
                busy = 0;
                if let Err(e) = sync_derived(target.root.clone()).await {
                    tracing::warn!(
                        root = %target.root.display(),
                        error = %format!("{e:#}"),
                        "auto re-index derived-vector sync failed"
                    );
                }
            }
        }
    }
}

/// Count one busy wait and restart the quiet period. False when the task must give up (its timer
/// is ended); the files stay dirty and the next write starts a new task.
fn wait_again(slot: &Mutex<AutoReindexState>, root: &Path, busy: &mut u32) -> bool {
    *busy += 1;
    if *busy > MAX_BUSY_RETRIES {
        end_timer(slot, root);
        return false;
    }
    locked(slot)
        .last_write
        .insert(root.to_path_buf(), Instant::now());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn env() -> AutoReindexEnv {
        AutoReindexEnv {
            enabled: true,
            debounce: Duration::from_secs(5),
        }
    }

    fn root() -> PathBuf {
        PathBuf::from("/proj")
    }

    // ---- the decisions, no clock and no embedder ----

    #[test]
    fn a_disabled_env_starts_no_timer() {
        let mut st = AutoReindexState::default();
        let off = AutoReindexEnv {
            enabled: false,
            ..env()
        };
        assert!(!note_write(&mut st, &root(), Instant::now(), &off, || true));
        assert_eq!(st.writes_seen, 1, "the write is counted before the gate");
        assert!(quiet_left(&st, &root(), Instant::now(), off.debounce).is_none());
    }

    #[test]
    fn a_root_with_no_index_starts_no_timer() {
        let mut st = AutoReindexState::default();
        assert!(!note_write(
            &mut st,
            &root(),
            Instant::now(),
            &env(),
            || false
        ));
        assert_eq!(st.writes_seen, 1);
    }

    #[test]
    fn the_first_write_starts_the_timer_and_a_second_only_restarts_the_wait() {
        let mut st = AutoReindexState::default();
        let t0 = Instant::now();
        assert!(note_write(&mut st, &root(), t0, &env(), || true));
        let t3 = t0 + Duration::from_secs(3);
        assert!(
            !note_write(&mut st, &root(), t3, &env(), || panic!(
                "index checked again"
            )),
            "a running timer is not started twice, and the index is not read again"
        );
        // 3 s after the second write: 2 s of the 5 s quiet period are left.
        let t6 = t0 + Duration::from_secs(6);
        assert_eq!(
            quiet_left(&st, &root(), t6, Duration::from_secs(5)),
            Some(Duration::from_secs(2))
        );
    }

    #[test]
    fn the_quiet_period_ends_after_the_debounce() {
        let mut st = AutoReindexState::default();
        let t0 = Instant::now();
        note_write(&mut st, &root(), t0, &env(), || true);
        assert!(quiet_left(
            &st,
            &root(),
            t0 + Duration::from_secs(5),
            Duration::from_secs(5)
        )
        .is_none());
    }

    // ---- the task, with a fake sync and simulated time ----

    struct Fixture {
        agent: Agent,
        slot: Arc<Mutex<AutoReindexState>>,
        target: ReindexTarget,
        lock_dir: tempfile::TempDir,
        calls: Arc<AtomicUsize>,
    }

    async fn fixture(dirty: &[&str]) -> Fixture {
        fixture_at(root(), u64::MAX, dirty).await
    }

    async fn fixture_at(root: PathBuf, max_index_bytes: u64, dirty: &[&str]) -> Fixture {
        let target = ReindexTarget {
            root,
            project_id: "auto-reindex-test".into(),
            ignored_paths: Default::default(),
            max_index_bytes,
            dirty: Arc::new(Mutex::new(dirty.iter().map(PathBuf::from).collect())),
        };
        let slot = Arc::new(Mutex::new(AutoReindexState::default()));
        // As `mark_file_dirty_for` does it: the first write starts the timer.
        assert!(note_write(
            &mut slot.lock().unwrap(),
            &target.root,
            Instant::now(),
            &env(),
            || true
        ));
        Fixture {
            agent: Agent::new(None).await.unwrap(),
            slot,
            target,
            lock_dir: tempfile::tempdir().unwrap(),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn timer_runs(f: &Fixture) -> bool {
        // A timer is gone when a new first write starts one again.
        let mut st = f.slot.lock().unwrap();
        let started = note_write(&mut st, &f.target.root, Instant::now(), &env(), || true);
        !started
    }

    #[tokio::test(start_paused = true)]
    async fn a_burst_runs_one_sync_after_the_quiet_period() {
        let f = fixture(&["a.rs", "b.rs"]).await;
        let calls = f.calls.clone();
        debounced_reindex(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                calls.fetch_add(1, Ordering::SeqCst);
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
        )
        .await;
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert!(f.target.dirty.lock().unwrap().is_empty());
        assert!(
            !timer_runs(&f),
            "the task ends its timer when nothing is dirty"
        );
    }

    /// A project with `n` indexable files of 100 bytes each, in a directory of its own.
    fn project_with_sources(n: usize) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..n {
            std::fs::write(dir.path().join(format!("f{i}.rs")), "x".repeat(100)).unwrap();
        }
        dir
    }

    /// The scope guard, applied to the timer task: a project over
    /// `max_index_bytes` is not synced (the sync embeds every new file in it, and no one is here to
    /// confirm), keeps its files dirty, and starts no timer again in this session.
    #[tokio::test(start_paused = true)]
    async fn a_scope_over_the_limit_runs_no_sync_and_is_not_walked_again() {
        let dir = project_with_sources(3);
        let f = fixture_at(dir.path().to_path_buf(), 150, &["f0.rs"]).await;
        let calls = f.calls.clone();
        debounced_reindex(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                calls.fetch_add(1, Ordering::SeqCst);
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
        )
        .await;
        assert_eq!(f.calls.load(Ordering::SeqCst), 0, "no sync");
        assert_eq!(f.target.dirty.lock().unwrap().len(), 1, "still dirty");
        let mut st = f.slot.lock().unwrap();
        assert!(
            !note_write(&mut st, &f.target.root, Instant::now(), &env(), || true),
            "the next write starts no timer for this root"
        );
        assert_eq!(st.writes_seen, 2, "the write is still counted");
    }

    /// The control of the test above: the same project under the limit is synced.
    #[tokio::test(start_paused = true)]
    async fn a_scope_under_the_limit_is_synced() {
        let dir = project_with_sources(3);
        let f = fixture_at(dir.path().to_path_buf(), 1000, &["f0.rs"]).await;
        let calls = f.calls.clone();
        debounced_reindex(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                calls.fetch_add(1, Ordering::SeqCst);
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
        )
        .await;
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert!(f.target.dirty.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_write_during_the_run_starts_a_second_run() {
        let f = fixture(&["a.rs"]).await;
        let calls = f.calls.clone();
        let (slot, dirty, root) = (
            f.slot.clone(),
            f.target.dirty.clone(),
            f.target.root.clone(),
        );
        debounced_reindex(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // What `mark_file_dirty_for` does when a tool writes during the sync.
                    dirty.lock().unwrap().insert(PathBuf::from("late.rs"));
                    note_write(
                        &mut slot.lock().unwrap(),
                        &root,
                        Instant::now(),
                        &env(),
                        || true,
                    );
                }
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
        )
        .await;
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
        assert!(f.target.dirty.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_sync_stops_the_task_and_keeps_the_files_dirty() {
        let f = fixture(&["a.rs"]).await;
        let calls = f.calls.clone();
        debounced_reindex(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                calls.fetch_add(1, Ordering::SeqCst);
                async { Err(anyhow::anyhow!("embedder down")) }
            },
        )
        .await;
        assert_eq!(
            f.calls.load(Ordering::SeqCst),
            1,
            "no retry loop on a broken embedder"
        );
        assert_eq!(
            f.target.dirty.lock().unwrap().len(),
            1,
            "the file is still dirty"
        );
        assert!(
            !timer_runs(&f),
            "the timer ends, so the next write starts a new task"
        );
    }

    // mutation: drop the `sync_derived` call in `debounced_reindex_with_derived`, or propagate its
    // error into `IndexingState::Failed` / re-dirty files.
    #[tokio::test(start_paused = true)]
    async fn derived_sync_runs_after_successful_code_sync_and_ignores_derived_error() {
        let f = fixture(&["docs/notes.md"]).await;
        let code_calls = f.calls.clone();
        let derived_roots = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let derived_roots_cb = derived_roots.clone();
        debounced_reindex_with_derived(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                code_calls.fetch_add(1, Ordering::SeqCst);
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
            move |root| {
                derived_roots_cb.lock().unwrap().push(root);
                async { Err(anyhow::anyhow!("derived embedder offline")) }
            },
        )
        .await;
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            *derived_roots.lock().unwrap(),
            vec![f.target.root.clone()],
            "derived sync must run for the checkout root after a successful code sync"
        );
        assert!(
            matches!(
                *f.agent.indexing.lock().unwrap(),
                IndexingState::Done { .. }
            ),
            "a derived sync error must not mark the code sync Failed"
        );
        assert!(
            f.target.dirty.lock().unwrap().is_empty(),
            "a derived sync error must not re-dirty files"
        );
        assert!(!timer_runs(&f));
    }

    /// The slot of the build says `Done` before the derived vectors are written, so the timer's own
    /// state must cover both.
    #[tokio::test(start_paused = true)]
    async fn a_root_is_building_from_the_code_sync_to_the_end_of_the_derived_vectors() {
        let f = fixture(&["docs/notes.md"]).await;
        assert!(!f.slot.lock().unwrap().is_building());
        assert!(f.slot.lock().unwrap().is_pending(), "the timer runs");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let look = |phase: &'static str| {
            let (slot, seen) = (f.slot.clone(), seen.clone());
            move || {
                let st = slot.lock().unwrap();
                let state = (phase, st.is_building(), st.is_pending());
                seen.lock().unwrap().push(state);
            }
        };
        let (in_code, in_derived) = (look("code"), look("derived"));
        debounced_reindex_with_derived(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                in_code();
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
            move |_root| {
                in_derived();
                async { Ok(()) }
            },
        )
        .await;
        assert_eq!(
            *seen.lock().unwrap(),
            [("code", true, false), ("derived", true, false)]
        );
        let st = f.slot.lock().unwrap();
        assert!(!st.is_building() && !st.is_pending());
    }

    // mutation: run `sync_derived` even when the code sync fails.
    #[tokio::test(start_paused = true)]
    async fn derived_sync_does_not_run_when_code_sync_fails() {
        let f = fixture(&["docs/notes.md"]).await;
        let derived_calls = Arc::new(AtomicUsize::new(0));
        let derived_calls_cb = derived_calls.clone();
        debounced_reindex_with_derived(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| async { Err(anyhow::anyhow!("code embedder down")) },
            move |_root| {
                derived_calls_cb.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            },
        )
        .await;
        assert_eq!(
            derived_calls.load(Ordering::SeqCst),
            0,
            "derived sync must not run when code sync fails"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_slot_that_stays_busy_ends_the_task_without_a_sync() {
        let f = fixture(&["a.rs"]).await;
        // A build of this process already holds the slot.
        f.agent
            .begin_project_sync("auto-reindex-test", Some(f.lock_dir.path()))
            .unwrap();
        let calls = f.calls.clone();
        debounced_reindex(
            f.agent.clone(),
            f.slot.clone(),
            f.target.clone(),
            env(),
            Some(f.lock_dir.path().to_path_buf()),
            move |_r, _p, _f, _i| {
                calls.fetch_add(1, Ordering::SeqCst);
                async { Ok((crate::retrieval::sync::SyncReport::default(), String::new())) }
            },
        )
        .await;
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            f.target.dirty.lock().unwrap().len(),
            1,
            "the write is not lost"
        );
        assert!(!timer_runs(&f));
    }

    /// Exercise the timer spawned by the write hook with the real sync callback. A child
    /// test process gives the production backend selection an isolated environment.
    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn a_write_in_a_linked_worktree_automatically_syncs_the_delta() {
        use crate::agent::{project_sync, IndexingState};
        use crate::librarian::derived::testkit::linked_worktree;
        use crate::retrieval::{client::RetrievalClient, index_state, sync::worktree_ids};

        const CHILD: &str = "CODESCOUT_TEST_AUTO_REINDEX_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let home = tempfile::tempdir().unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "agent::auto_reindex::tests::a_write_in_a_linked_worktree_automatically_syncs_the_delta",
                    "--nocapture",
                ])
                .env_clear()
                .envs(std::env::vars_os().filter(|(key, _)| {
                    key.eq_ignore_ascii_case("PATH") || key.eq_ignore_ascii_case("SYSTEMROOT")
                }))
                .env(CHILD, "1")
                .env("HOME", home.path())
                .env("USERPROFILE", home.path())
                .env("LOCALAPPDATA", home.path())
                .env("XDG_RUNTIME_DIR", home.path())
                .env("TMPDIR", home.path())
                .env("TEMP", home.path())
                .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
                .env("CODESCOUT_EMBEDDING_DIM", "3")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "child status: {}\n{stdout}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let mut server = mockito::Server::new_async().await;
        let _embeddings = server
            .mock("POST", "/v1/embeddings")
            .with_status(200)
            .with_body_from_request(|request| {
                let body: serde_json::Value = serde_json::from_slice(request.body().unwrap()).unwrap();
                let data: Vec<_> = body["input"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .map(|(index, _)| serde_json::json!({"embedding": [1.0, 0.0, 0.0], "index": index}))
                    .collect();
                serde_json::json!({"data": data}).to_string().into_bytes()
            })
            .create_async()
            .await;
        let project_toml = format!(
            "[project]\nname = \"auto-reindex-fixture\"\nlanguages = [\"rust\"]\n\
             [embeddings]\nmodel = \"fixture-model\"\nurl = \"{}/v1\"\n",
            server.url(),
        );
        let (_dir, main, wt, _) = linked_worktree(&[
            (".codescout/project.toml", &project_toml),
            ("src/a.rs", "fn original() {}\n"),
        ]);
        let (main_id, delta_id) = worktree_ids(&main, &wt);
        // The fixture puts the linked checkout under main. Exclude its files from main's index.
        project_sync::sync_once(main, main_id, false, vec![".worktrees/**".into()])
            .await
            .unwrap();
        index_state::write_index_state(&wt).unwrap();

        let agent = Agent::new(Some(wt.clone())).await.unwrap();
        let changed = wt.join("src/a.rs");
        std::fs::write(&changed, "fn edited() {}\n").unwrap();
        agent.mark_file_dirty_for(None, changed).await;

        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let state = locked(&agent.indexing).clone();
                match state {
                    IndexingState::Done { .. } => break,
                    IndexingState::Failed(error) => panic!("automatic sync failed: {error}"),
                    _ => tokio::time::sleep(Duration::from_millis(20)).await,
                }
            }
        })
        .await
        .expect("automatic sync should complete after the debounce");

        let client = RetrievalClient::from_env(Some(&wt)).await.unwrap();
        let collection = client.config.collection("code_chunks");
        let (chunks, files) = client
            .project_index_stats(&collection, &delta_id)
            .await
            .unwrap();
        assert!(
            chunks > 0 && files == 1,
            "the automatic sync must write the edited file to the worktree delta: {chunks} chunks, {files} files"
        );
        let state = index_state::read_index_state(&wt).unwrap();
        assert_eq!(state.dirty_paths, ["src/a.rs"]);
    }
}
