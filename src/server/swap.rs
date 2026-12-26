//! What this server tells the launcher that it runs under: whether a new release may take its
//! place now.

use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Value};

use super::CodeScoutServer;
use crate::agent::{IndexingState, LibraryIndexState};

/// The private method by which the launcher asks.
pub(super) const SWAP_READY: &str = "codescout/swapReady";

/// How the launcher started this server.
#[derive(Debug, Clone, Copy)]
pub struct Launched {
    pub client_pid: u32,
    /// Unix seconds. `None`: this server took nobody's place.
    pub swapped_at: Option<i64>,
}

/// The answer to [`SWAP_READY`]: the session that the next server serves, or why not now.
pub(super) async fn answer(server: &CodeScoutServer) -> Value {
    let why = blockers(server).await;
    if !why.is_empty() {
        return json!({"ready": false, "why": why.join("; ")});
    }
    // The change of a session is only looked at: the next tool call must still see it.
    let session = server.rendezvous.lock().peek();
    json!({"ready": true, "session": session})
}

/// What a swap would cut off or lose now. Empty: a new release may take over.
///
/// A root that a subagent was given does not count: it is saved on disk, where the next server
/// reads it.
pub async fn blockers(server: &CodeScoutServer) -> Vec<String> {
    let agent = &server.agent;
    // Both under one lock: a reindex that starts between two looks would be in neither.
    let (building, reindex_pending) = {
        let auto = locked(&agent.auto_reindex);
        (auto.is_building(), auto.is_pending())
    };
    let indexing = building
        || matches!(*locked(&agent.indexing), IndexingState::Running { .. })
        || locked(&agent.library_index_states).values().any(|state| {
            matches!(
                state,
                LibraryIndexState::FetchingSources { .. } | LibraryIndexState::Indexing { .. }
            )
        });
    let (checking, undelivered) = agent.build_check.busy_and_notice();
    let moved = agent.project_root().await != server.start_root;
    let looks = [
        (
            server.output_buffer.has_running_job(),
            "a background job is running",
        ),
        (indexing, "an index build is running"),
        (checking, "a build check is running or pending"),
        (undelivered, "a build check result is not delivered yet"),
        (reindex_pending, "a reindex is pending"),
        (
            moved,
            "the active project is not the one the server started with",
        ),
    ];
    looks
        .into_iter()
        .filter(|(blocks, _)| *blocks)
        .map(|(_, why)| why.to_string())
        .collect()
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::super::test_support::make_server;
    use super::*;
    use crate::agent::auto_reindex::{note_write, AutoReindexEnv, Building};
    use crate::agent::build_check::BuildCheckState;
    use crate::tools::output_buffer::{BackgroundJob, JobState};

    const JOB: &str = "a background job is running";
    const INDEX: &str = "an index build is running";
    const CHECK: &str = "a build check is running or pending";
    const NOTICE: &str = "a build check result is not delivered yet";
    const REINDEX: &str = "a reindex is pending";
    const PROJECT: &str = "the active project is not the one the server started with";

    fn start_job(server: &CodeScoutServer) -> String {
        server.output_buffer.store_background(BackgroundJob {
            log_path: "/no/such/log".into(),
            command: "sleep 9".into(),
            state: JobState::Running,
            unfiltered_output: None,
        })
    }

    fn end_job(server: &CodeScoutServer, id: &str) {
        let ended = JobState::Exited { code: Some(0) };
        server.output_buffer.set_job_state(id, ended);
    }

    #[tokio::test]
    async fn an_idle_server_is_ready() {
        let (_dir, server) = make_server().await;
        assert_eq!(blockers(&server).await, [""; 0]);
        let answer = answer(&server).await;
        assert_eq!(answer, json!({"ready": true, "session": null}));
    }

    #[tokio::test]
    async fn a_background_job_blocks_until_it_ends() {
        let (_dir, server) = make_server().await;
        let job = start_job(&server);
        assert_eq!(blockers(&server).await, [JOB]);
        end_job(&server, &job);
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    /// The buffer drops the oldest handle when too many jobs run; that job still runs.
    #[tokio::test]
    async fn a_job_without_a_handle_blocks_too() {
        let (_dir, server) = make_server().await;
        let jobs: Vec<String> = (0..30).map(|_| start_job(&server)).collect();
        assert!(server.output_buffer.get_background(&jobs[0]).is_none());
        for job in &jobs[1..] {
            end_job(&server, job);
        }
        assert_eq!(blockers(&server).await, [JOB]);
        end_job(&server, &jobs[0]);
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn an_index_build_of_the_project_blocks() {
        let (_dir, server) = make_server().await;
        *server.agent.indexing.lock().unwrap() = IndexingState::Running {
            done: 0,
            total: 0,
            eta_secs: None,
        };
        assert_eq!(blockers(&server).await, [INDEX]);
        *server.agent.indexing.lock().unwrap() = IndexingState::Failed("offline".into());
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    /// An automatic build goes on after `IndexingState` says that it is done.
    #[tokio::test]
    async fn an_automatic_index_build_blocks_to_its_end() {
        let (_dir, server) = make_server().await;
        let building = Building::start(&server.agent.auto_reindex, Path::new("/w"));
        assert_eq!(blockers(&server).await, [INDEX]);
        drop(building);
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn an_index_build_of_a_library_blocks() {
        let (_dir, server) = make_server().await;
        let set = |state| server.agent.set_library_state("serde", state);
        set(LibraryIndexState::FetchingSources {
            command: "cargo fetch".into(),
        });
        assert_eq!(blockers(&server).await, [INDEX]);
        set(LibraryIndexState::Indexing { done: 1, total: 2 });
        assert_eq!(blockers(&server).await, [INDEX]);
        set(LibraryIndexState::Done {
            chunks: 2,
            version: String::new(),
        });
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn a_build_check_blocks_while_it_runs_and_while_a_write_waits_for_one() {
        let (_dir, server) = make_server().await;
        // Not the checkout of the project: a session can write in a second one.
        let check = server.agent.build_check.of(Path::new("/w"));
        check.lock().unwrap().begin(std::time::Instant::now());
        assert_eq!(blockers(&server).await, [CHECK]);
        check.lock().unwrap().state = BuildCheckState::Idle;
        assert_eq!(blockers(&server).await, [""; 0]);
        check.lock().unwrap().defer();
        assert_eq!(blockers(&server).await, [CHECK]);
        check.lock().unwrap().pending = false;
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn a_break_that_the_agent_has_not_heard_of_blocks_until_it_is_delivered() {
        let (_dir, server) = make_server().await;
        let check = server.agent.build_check.of(Path::new("/w"));
        let done = |my_break| BuildCheckState::Done {
            my_break,
            delivered: false,
        };
        check.lock().unwrap().state = done(None);
        assert_eq!(blockers(&server).await, [""; 0]);
        check.lock().unwrap().state = done(Some("src/a.rs:1: error".into()));
        assert_eq!(blockers(&server).await, [NOTICE]);
        assert!(server.agent.build_check.pending_notice().is_some());
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn a_pending_reindex_blocks() {
        let (_dir, server) = make_server().await;
        let env = AutoReindexEnv {
            enabled: true,
            debounce: Duration::from_secs(5),
        };
        assert!(note_write(
            &mut server.agent.auto_reindex.lock().unwrap(),
            Path::new("/w"),
            tokio::time::Instant::now(),
            &env,
            || true,
        ));
        assert_eq!(blockers(&server).await, [REINDEX]);
    }

    #[tokio::test]
    async fn another_active_project_blocks_until_the_first_is_active_again() {
        let (_dir, server) = make_server().await;
        let first = server.agent.project_root().await.unwrap();
        let other = tempfile::tempdir().unwrap();
        let activate = |root: &Path| server.agent.activate(root.to_path_buf());
        activate(other.path()).await.unwrap();
        assert_eq!(blockers(&server).await, [PROJECT]);
        activate(&first).await.unwrap();
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    /// The first activation of a server that started with no project makes that project its home,
    /// but a new server would start with none.
    #[tokio::test]
    async fn a_project_that_a_server_without_one_activated_blocks() {
        let (dir, server) = super::super::test_support::make_server_no_project().await;
        assert_eq!(blockers(&server).await, [""; 0]);
        let root = dir.path().to_path_buf();
        server.agent.activate(root).await.unwrap();
        assert_eq!(blockers(&server).await, [PROJECT]);
    }

    /// It is saved on disk, and the next server reads it there.
    #[tokio::test]
    async fn a_root_of_a_subagent_does_not_block() {
        let (_dir, server) = make_server().await;
        let other = tempfile::tempdir().unwrap();
        let root = other.path().canonicalize().unwrap();
        let agent = &server.agent;
        agent.set_principal_root("sess/agent-a", root.clone()).await;
        assert_eq!(agent.principal_root("sess/agent-a").await, Some(root));
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn a_no_names_every_blocker() {
        let (_dir, server) = make_server().await;
        start_job(&server);
        server
            .agent
            .build_check
            .of(Path::new("/w"))
            .lock()
            .unwrap()
            .defer();
        let why = format!("{JOB}; {CHECK}");
        assert_eq!(answer(&server).await, json!({"ready": false, "why": why}));
    }

    /// After `/clear` the hook names a new session in the slot. The answer carries it, and the
    /// next tool call must still see the change, or the guides of the old session stay held back.
    #[tokio::test]
    async fn the_answer_names_the_session_of_the_slot_and_leaves_the_change_to_the_next_call() {
        let (_dir, server) = make_server().await;
        let path = server.rendezvous.lock().path().unwrap().to_path_buf();
        let mut slot: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        slot["session"] = "after-clear".into();
        slot["hook_at"] = json!(chrono::Utc::now());
        std::fs::write(&path, slot.to_string()).unwrap();
        let ready = json!({"ready": true, "session": "after-clear"});
        assert_eq!(answer(&server).await, ready);
        assert_eq!(answer(&server).await, ready);
        let changed = server.rendezvous.lock().poll();
        assert_eq!(changed.as_deref(), Some("after-clear"));
    }
}
