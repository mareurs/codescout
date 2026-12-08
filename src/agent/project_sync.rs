//! The one background sync of a project's index: `index(action=build)` starts it, and
//! so does anything else that moves the index to match the tree.
//!
//! Two steps, in this order. `begin_project_sync` claims the single `IndexingState` slot
//! (refusing when this process or another one already syncs). `spawn_project_sync`
//! then runs the sync on a task and leaves `Done`, `Idle` or `Failed` in that slot.
//! The preflight scope check stays with the caller: it may need to ask the user.

use super::{Agent, IndexingState};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Why `begin_project_sync` did not claim the slot.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BeginRefusal {
    /// This process already has a sync running.
    AlreadyRunning,
    /// Another process holds the index lock; the pid is unknown when the lock file has none.
    HeldElsewhere(Option<u32>),
}

/// Everything the sync task needs, captured before it starts.
pub(crate) struct ProjectSyncJob {
    pub root: PathBuf,
    pub project_id: String,
    pub force: bool,
    pub ignore_patterns: Vec<String>,
    /// Cleared when the sync succeeds.
    pub dirty_files: Option<Arc<Mutex<HashSet<PathBuf>>>>,
    pub progress: Option<Arc<crate::progress::ProgressReporter>>,
}

impl Agent {
    /// Claim the `IndexingState` slot for a project sync, or say why not.
    ///
    /// `lock_dir` is a test seam, as `SyncOpts::index_lock_dir` is: `None` reads the per-user
    /// runtime dir where the index lock lives, `Some(dir)` reads `dir` instead.
    pub(crate) fn begin_project_sync(
        &self,
        project_id: &str,
        lock_dir: Option<&std::path::Path>,
    ) -> Result<(), BeginRefusal> {
        let mut state = self.indexing.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*state, IndexingState::Running { .. }) {
            return Err(BeginRefusal::AlreadyRunning);
        }

        // Guard against concurrent runs — a DIFFERENT process. Checked
        // synchronously, before committing to `Running`, so a doomed spawn
        // never corrupts `self.indexing` with a stale `Failed(...)` that
        // has nothing to do with this agent's own request. See
        // docs/issues/archive/2026-08-24-index-status-lock-contention-reads-as-failed.md.
        let holder = match lock_dir {
            Some(dir) => crate::retrieval::index_lock::peek_in(dir, project_id),
            None => crate::retrieval::index_lock::peek(project_id),
        };
        if let Some(holder_pid) = holder {
            return Err(BeginRefusal::HeldElsewhere(holder_pid));
        }

        *state = IndexingState::Running {
            done: 0,
            total: 0,
            eta_secs: None,
        };
        Ok(())
    }

    /// Run the sync on a task. The caller must have claimed the slot with `begin_project_sync`.
    pub(crate) fn spawn_project_sync(&self, job: ProjectSyncJob) {
        tracing::info!(force = job.force, "spawning sync task for project");
        let task = tokio::spawn(run_project_sync(
            job,
            self.indexing.clone(),
            self.active_sync_abort.clone(),
        ));
        *self
            .active_sync_abort
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(task.abort_handle());
    }
}

/// The sync itself, to the end: leaves `Done`, `Idle` or `Failed` in `state_arc` and clears
/// `sync_abort_for_task`. A caller that must act after the sync awaits this; `spawn_project_sync`
/// puts it on a task.
pub(crate) async fn run_project_sync(
    job: ProjectSyncJob,
    state_arc: Arc<Mutex<IndexingState>>,
    sync_abort_for_task: Arc<Mutex<Option<tokio::task::AbortHandle>>>,
) {
    run_project_sync_with(job, state_arc, sync_abort_for_task, sync_once).await
}

/// The embedding and the store: builds the client and runs `sync_project`, or `sync_worktree`
/// in a linked worktree. The one part of a project sync that needs an embedder.
pub(crate) async fn sync_once(
    root: PathBuf,
    project_id: String,
    force: bool,
    ignore_patterns: Vec<String>,
) -> anyhow::Result<(crate::retrieval::sync::SyncReport, String)> {
    sync_once_on(
        root,
        project_id,
        force,
        ignore_patterns,
        crate::retrieval::code_store::VectorBackend::resolve(),
    )
    .await
}

/// [`sync_once`] on a backend the caller names instead of the one the environment selects.
pub(crate) async fn sync_once_on(
    root: PathBuf,
    project_id: String,
    force: bool,
    ignore_patterns: Vec<String>,
    backend: crate::retrieval::code_store::VectorBackend,
) -> anyhow::Result<(crate::retrieval::sync::SyncReport, String)> {
    tracing::info!("constructing RetrievalClient::from_env");
    let client =
        crate::retrieval::client::RetrievalClient::from_env_on(Some(&root), backend).await?;

    // A linked worktree gets its own delta sync: reuse main's vectors
    // for byte-identical files, embed only what differs under
    // `<main>@<worktree>`, and record the paths main must not be asked
    // for. `sync_worktree` is reachable ONLY from this path -- never
    // from `semantic_search`, which stays a pure read with no intent
    // gate for an embedder failure to surface under.
    if let Some(main_repo) =
        crate::prompts::detect_worktree_info(&root).and_then(|info| info.main_repo)
    {
        // Both ids derived together, once -- see `worktree_ids`'s doc
        // comment. `semantic_search`'s query-side branch must land on
        // the exact same `delta_id`, so this is the ONE call both
        // sides go through.
        let (main_project_id, delta_id) = crate::retrieval::sync::worktree_ids(&main_repo, &root);
        let collection = client.config.collection("code_chunks");
        tracing::info!(
            main_repo = ?main_repo,
            main_project_id = %main_project_id,
            "worktree detected -- syncing delta against main instead of sync_project"
        );
        let report = crate::retrieval::sync::sync_worktree(
            client.code_store.as_ref(),
            &root,
            &main_project_id,
            &collection,
            &*client.embedder,
            force,
            &ignore_patterns,
            None,
            // Production: snapshot the live process inside sync_worktree.
            None,
        )
        .await?;

        // Report what the operator can't see from added/deleted alone:
        // the delta's total chunk count and how many paths main is now
        // excluded from serving.
        let (delta_chunks, _) = client
            .project_index_stats(&collection, &delta_id)
            .await
            .unwrap_or((0, 0));
        let dirty_count = crate::retrieval::index_state::read_index_state(&root)
            .map(|s| s.dirty_paths.len())
            .unwrap_or(0);
        Ok((
            report,
            format!(" delta_chunks={delta_chunks} dirty_paths={dirty_count}"),
        ))
    } else {
        tracing::info!("RetrievalClient ready, calling sync_project");
        let opts = crate::retrieval::sync::SyncOpts {
            force_reindex: force,
            record_index_state: true,
            ignore_patterns: ignore_patterns.clone(),
            ..Default::default()
        };
        let report = client.sync_project(&project_id, &root, opts).await?;
        Ok((report, String::new()))
    }
}

pub(crate) async fn run_project_sync_with<F, Fut>(
    job: ProjectSyncJob,
    state_arc: Arc<Mutex<IndexingState>>,
    sync_abort_for_task: Arc<Mutex<Option<tokio::task::AbortHandle>>>,
    sync: F,
) where
    F: FnOnce(PathBuf, String, bool, Vec<String>) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<(crate::retrieval::sync::SyncReport, String)>>,
{
    let ProjectSyncJob {
        root,
        project_id,
        force,
        ignore_patterns,
        dirty_files: dirty_files_arc,
        progress,
    } = job;
    // sync_project does not yet stream incremental progress; that deeper
    // wiring is tracked separately. `progress` (opt-in via progressToken)
    // is moved in so future increments can report safely. IndexingState
    // stays at Running{done:0, total:0} until completion sets Done/Failed.
    let _progress = progress;

    tracing::info!("sync task entered");
    crate::heartbeat::note_background_op(&format!("index:{project_id}"));
    // The sync indexes what the tree holds from here on, so it claims the dirty set now: a path
    // marked while it runs lands in the empty set and survives. A failed sync gives its claim
    // back. Clearing the whole set at the end would drop a write that landed mid-run.
    let claimed: Option<HashSet<PathBuf>> = dirty_files_arc
        .as_ref()
        .map(|arc| std::mem::take(&mut *arc.lock().unwrap_or_else(|e| e.into_inner())));
    let sync_result = sync(root, project_id.clone(), force, ignore_patterns).await;
    if sync_result.is_err() {
        if let (Some(arc), Some(claimed)) = (&dirty_files_arc, claimed) {
            arc.lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(claimed);
        }
    }

    // Drop the MutexGuard before any `.await` — MutexGuard is !Send.
    {
        let mut state = state_arc.lock().unwrap_or_else(|e| e.into_inner());
        *state = match sync_result {
            Ok((report, extra_detail)) => {
                tracing::info!(
                    added = report.added,
                    deleted = report.deleted,
                    skipped = report.skipped.len(),
                    elapsed_ms = report.elapsed_ms,
                    extra_detail,
                    "sync task succeeded",
                );
                // A sync that skipped chunks produced an INCOMPLETE index, and
                // saying so is the whole point of threading `skipped` up here:
                // nothing marks a skipped chunk dirty, so a later no-op sync
                // will never reconcile it. Silence here is what let an index
                // missing a whole directory read as healthy
                // (docs/issues/archive/2026-08-26-index-status-claims-complete-without-checking-coverage.md).
                if !report.skipped.is_empty() {
                    tracing::warn!(
                        skipped = report.skipped.len(),
                        sample = ?report.skipped.iter().take(10).collect::<Vec<_>>(),
                        "index is INCOMPLETE: the embedder refused these chunks",
                    );
                }
                let skipped_detail = if report.skipped.is_empty() {
                    String::new()
                } else {
                    format!(
                        " skipped={} INDEX INCOMPLETE (first: {})",
                        report.skipped.len(),
                        report
                            .skipped
                            .iter()
                            .take(3)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                IndexingState::Done {
                    files_indexed: report.added + report.updated,
                    files_deleted: report.deleted,
                    detail: format!(
                        "elapsed_ms={}{extra_detail}{skipped_detail}",
                        report.elapsed_ms
                    ),
                    // Total counts now live in Qdrant — IndexStatus
                    // re-route (task #91) will scroll the collection
                    // for these. For now leave 0 to avoid a sqlite
                    // round-trip that step 8 will delete anyway.
                    total_files: 0,
                    total_chunks: 0,
                }
            }
            Err(e)
                if e.downcast_ref::<crate::retrieval::index_lock::LockHeldError>()
                    .is_some() =>
            {
                // Lost the lock race in the narrow window between this
                // task's pre-spawn peek (IndexProject::call) and its own
                // acquire attempt inside sync_project. Benign — someone
                // else is genuinely indexing — so step back to Idle
                // rather than freezing at Failed(...) for a request this
                // agent effectively withdrew.
                tracing::info!(
                    "sync task deferred: lost the index lock race after \
                             passing the pre-spawn peek"
                );
                IndexingState::Idle
            }
            Err(e) => {
                tracing::error!(error = %e, "sync task failed");
                IndexingState::Failed(e.to_string())
            }
        };
    }

    // Clear the abort handle slot — the task is done, nothing to cancel.
    *sync_abort_for_task
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retrieval::index_lock;

    fn is_running(agent: &Agent) -> bool {
        matches!(
            *agent.indexing.lock().unwrap(),
            IndexingState::Running { .. }
        )
    }

    #[tokio::test]
    async fn a_free_slot_is_claimed_and_left_running() {
        let agent = Agent::new(None).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(agent.begin_project_sync("p-free", Some(dir.path())), Ok(()));
        assert!(is_running(&agent), "a claimed slot reads Running");
    }

    #[tokio::test]
    async fn a_running_slot_is_refused_and_stays_running() {
        let agent = Agent::new(None).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        agent
            .begin_project_sync("p-twice", Some(dir.path()))
            .unwrap();
        assert_eq!(
            agent.begin_project_sync("p-twice", Some(dir.path())),
            Err(BeginRefusal::AlreadyRunning)
        );
        assert!(is_running(&agent), "the first claim is not released");
    }

    #[tokio::test]
    async fn a_lock_held_by_another_run_is_refused_and_the_slot_stays_idle() {
        let agent = Agent::new(None).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let _held = index_lock::acquire_in(dir.path(), "p-held").unwrap();
        assert_eq!(
            agent.begin_project_sync("p-held", Some(dir.path())),
            Err(BeginRefusal::HeldElsewhere(Some(std::process::id())))
        );
        assert!(
            matches!(*agent.indexing.lock().unwrap(), IndexingState::Idle),
            "a refused claim must not leave a stale state in the slot"
        );
    }

    // ---- the dirty set around a sync ----

    type Dirty = Arc<Mutex<HashSet<PathBuf>>>;

    fn dirty_of(paths: &[&str]) -> Dirty {
        Arc::new(Mutex::new(paths.iter().map(PathBuf::from).collect()))
    }

    fn contents(d: &Dirty) -> HashSet<PathBuf> {
        d.lock().unwrap().clone()
    }

    /// Runs the bookkeeping of a sync around a fake sync (no embedder). `during` runs inside
    /// the sync, as a write tool would; `ok` picks the sync's outcome. Returns the state left.
    async fn run_fake_sync(dirty: &Dirty, ok: bool, during: impl FnOnce()) -> IndexingState {
        let state = Arc::new(Mutex::new(IndexingState::Running {
            done: 0,
            total: 0,
            eta_secs: None,
        }));
        let job = ProjectSyncJob {
            root: PathBuf::from("/nonexistent-root"),
            project_id: "p".into(),
            force: false,
            ignore_patterns: Vec::new(),
            dirty_files: Some(dirty.clone()),
            progress: None,
        };
        run_project_sync_with(
            job,
            state.clone(),
            Arc::new(Mutex::new(None)),
            move |_root, _id, _force, _ignore| async move {
                during();
                if ok {
                    Ok((crate::retrieval::sync::SyncReport::default(), String::new()))
                } else {
                    Err(anyhow::anyhow!("embedder down"))
                }
            },
        )
        .await;
        let left = std::mem::replace(&mut *state.lock().unwrap(), IndexingState::Idle);
        left
    }

    #[tokio::test]
    async fn a_successful_sync_clears_the_files_it_indexed() {
        let dirty = dirty_of(&["a.rs", "b.rs"]);
        let state = run_fake_sync(&dirty, true, || {}).await;
        assert!(
            matches!(state, IndexingState::Done { .. }),
            "a successful sync leaves Done"
        );
        assert!(contents(&dirty).is_empty());
    }

    #[tokio::test]
    async fn a_file_marked_dirty_during_the_sync_stays_dirty() {
        let dirty = dirty_of(&["a.rs"]);
        let d = dirty.clone();
        run_fake_sync(&dirty, true, move || {
            d.lock().unwrap().insert(PathBuf::from("new.rs"));
        })
        .await;
        assert_eq!(
            contents(&dirty),
            dirty_of(&["new.rs"]).lock().unwrap().clone()
        );
    }

    #[tokio::test]
    async fn a_file_marked_again_during_the_sync_stays_dirty() {
        let dirty = dirty_of(&["a.rs"]);
        let d = dirty.clone();
        run_fake_sync(&dirty, true, move || {
            d.lock().unwrap().insert(PathBuf::from("a.rs"));
        })
        .await;
        assert_eq!(
            contents(&dirty),
            dirty_of(&["a.rs"]).lock().unwrap().clone()
        );
    }

    #[tokio::test]
    async fn a_failed_sync_gives_the_dirty_files_back() {
        let dirty = dirty_of(&["a.rs"]);
        let d = dirty.clone();
        let state = run_fake_sync(&dirty, false, move || {
            d.lock().unwrap().insert(PathBuf::from("new.rs"));
        })
        .await;
        assert!(
            matches!(state, IndexingState::Failed(_)),
            "a failed sync leaves Failed"
        );
        assert_eq!(
            contents(&dirty),
            dirty_of(&["a.rs", "new.rs"]).lock().unwrap().clone()
        );
    }
}
