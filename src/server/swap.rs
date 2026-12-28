//! A server under a launcher: what it tells the launcher (whether a new release may take its
//! place now), what the launcher tells it (that another server died and it took over), and what
//! the agent reads (what a swap or a death took away, and which release waits).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use rmcp::model::CallToolResult;
use rmcp::ErrorData as McpError;
use serde_json::{json, Value};

use super::CodeScoutServer;
use crate::agent::{Agent, IndexingState, LibraryIndexState};
use crate::launcher::took_over::{local_hour_minute, TookOver};
use crate::launcher::{marker, swaps_under};
use crate::tools::guide_emit::trailing_block;
use crate::tools::output_buffer::OutputBuffer;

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

/// Takes in that another server died and that this one took over. The launcher holds the client's
/// lines until the answer.
pub(super) async fn take_over(
    server: &CodeScoutServer,
    params: Option<Value>,
) -> Result<Value, McpError> {
    let word: TookOver = serde_json::from_value(params.unwrap_or_default())
        .map_err(|error| McpError::invalid_params(error.to_string(), None))?;
    tracing::info!(?word, "took over from a server that died");
    server.agent.reread_principal_roots();
    // A server that is locked to one project runs every call there.
    if server.locked_project_root.is_none() {
        server.agent.take_over_default(&word).await;
    }
    *locked(&server.swap_line) = Some(word.line(build_sha()));
    Ok(json!({}))
}

/// What a swap would cut off or lose now. Empty: a new release may take over.
///
/// A root that a subagent was given does not count: it is saved on disk, where the next server
/// reads it.
pub async fn blockers(server: &CodeScoutServer) -> Vec<String> {
    let start_root = server.start_root.as_deref();
    blockers_of(&server.agent, &server.output_buffer, start_root).await
}

/// [`blockers`], from the parts that a tool call holds too.
async fn blockers_of(
    agent: &Agent,
    output_buffer: &OutputBuffer,
    start_root: Option<&Path>,
) -> Vec<String> {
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
    let moved = agent.project_root().await.as_deref() != start_root;
    let looks = [
        (
            output_buffer.has_running_job(),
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
        (
            agent.default_is_lost(),
            "no project was activated since codescout ended unexpectedly",
        ),
    ];
    looks
        .into_iter()
        .filter(|(blocks, _)| *blocks)
        .map(|(_, why)| why.to_string())
        .collect()
}

/// What a launched server compares to name a release that waits.
pub struct ReleaseWatch {
    /// The release marker.
    marker: PathBuf,
    /// The program that this server runs.
    program: PathBuf,
    /// The project that the server started with.
    start_root: Option<PathBuf>,
    /// SHA-256 of `program`, once it was read.
    build: OnceLock<String>,
}

impl ReleaseWatch {
    pub(crate) fn new(marker: PathBuf, program: PathBuf) -> Self {
        Self {
            marker,
            program,
            start_root: None,
            build: OnceLock::new(),
        }
    }

    /// The marker of this user and the program of this process.
    pub(super) fn of_this_process() -> Option<Self> {
        Some(Self::new(marker::default_path()?, running_program()?))
    }

    /// Reads the whole program until one read succeeds: not for an async thread.
    fn running_build(&self) -> Option<String> {
        if let Some(build) = self.build.get() {
            return Some(build.clone());
        }
        match marker::sha256_of(&self.program) {
            Ok(build) => Some(self.build.get_or_init(|| build).clone()),
            Err(error) => {
                let program = self.program.display();
                tracing::warn!("cannot read the running program {program}: {error}");
                None
            }
        }
    }
}

/// On Linux this link opens the file that runs, also after a release replaced it.
fn running_program() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        Some(PathBuf::from("/proc/self/exe"))
    } else {
        std::env::current_exe().ok()
    }
}

impl CodeScoutServer {
    /// Takes in how the launcher started this server.
    pub(super) fn with_launched(self, launched: Launched, watch: Option<ReleaseWatch>) -> Self {
        if let Some(at) = launched.swapped_at {
            let since = local_hour_minute(at);
            *locked(&self.swap_line) = Some(swap_line(&since));
            self.output_buffer.note_swap(since);
        }
        if let Some(mut watch) = watch {
            watch.start_root = self.start_root.clone();
            let watch = Arc::new(watch);
            // Without `/proc` the path holds this program only until the next release.
            #[cfg(not(target_os = "linux"))]
            {
                let early = watch.clone();
                tokio::task::spawn_blocking(move || early.running_build());
            }
            self.agent.watch_releases(watch);
        }
        self
    }

    /// The first tool result after a swap or a death ends with the line that says so.
    pub(super) fn end_with_swap_line(&self, mut result: CallToolResult) -> CallToolResult {
        if let Some(line) = locked(&self.swap_line).take() {
            result.content.push(trailing_block(line));
        }
        result
    }
}

/// The build of this binary: the marker can name a newer one by now.
fn build_sha() -> &'static str {
    let sha = env!("CODESCOUT_GIT_SHA_FULL");
    sha.get(..9).unwrap_or(sha)
}

/// What the agent reads after a swap.
fn swap_line(since: &str) -> String {
    format!(
        "codescout now runs {} (since {since}, no /mcp needed); handles (@cmd_, @tool_, @bg_, \
         @file_, @ack_) and write approvals from before are gone.",
        build_sha()
    )
}

/// The release that waits to replace this server, for `workspace(action="status")`. `None`: a
/// client under which no release is put in place, no launcher, no marker, or the marker names the
/// running build.
pub(crate) async fn release_waiting(
    agent: &Agent,
    output_buffer: &OutputBuffer,
    client_name: Option<&str>,
) -> Option<Value> {
    if !swaps_under(client_name) {
        return None;
    }
    let watch = agent.release_watch()?;
    let named = marker::read(&watch.marker)?;
    let hashing = watch.clone();
    let running = tokio::task::spawn_blocking(move || hashing.running_build())
        .await
        .ok()??;
    if running == named.sha256 {
        return None;
    }
    let blocked_by = blockers_of(agent, output_buffer, watch.start_root.as_deref()).await;
    Some(json!({"git_sha": named.git_sha, "blocked_by": blocked_by}))
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use chrono::TimeZone;

    use super::super::test_support::{make_server, shared_ctx};
    use super::*;
    use crate::agent::auto_reindex::{note_write, AutoReindexEnv, Building};
    use crate::agent::build_check::BuildCheckState;
    use crate::tools::config::Workspace;
    use crate::tools::output_buffer::{ref_gone_hint, BackgroundJob, JobState};
    use crate::tools::{Tool, ToolContext};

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

    /// The timer of the automatic build says itself that it builds, whatever `IndexingState` says.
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

    const SWAPPED_AT: i64 = 1_700_000_000;

    fn hour_minute() -> String {
        let at = chrono::Local.timestamp_opt(SWAPPED_AT, 0).unwrap();
        at.format("%H:%M").to_string()
    }

    fn launched(server: CodeScoutServer, swapped_at: Option<i64>) -> CodeScoutServer {
        let how = Launched {
            client_pid: std::process::id(),
            swapped_at,
        };
        server.with_launched(how, None)
    }

    /// The text blocks of one tool call.
    async fn call(server: &CodeScoutServer, tool: &str, input: Value) -> Vec<String> {
        let result = server.call_tool_by_name(tool, input).await.unwrap();
        result
            .content
            .iter()
            .map(|block| block.as_text().unwrap().text.clone())
            .collect()
    }

    /// The hint of the refusal that the call gets.
    async fn hint_of(server: &CodeScoutServer, tool: &str, input: Value) -> String {
        let blocks = call(server, tool, input.clone()).await;
        let body: Value = serde_json::from_str(&blocks[0]).unwrap_or_default();
        let hint = body["hint"].as_str().map(str::to_string);
        hint.unwrap_or_else(|| panic!("no hint: {tool} {input}: {}", blocks[0]))
    }

    fn says_the_swap(blocks: &[String]) -> usize {
        let says = |block: &&String| block.contains("codescout now runs");
        blocks.iter().filter(says).count()
    }

    #[tokio::test]
    async fn the_first_result_after_a_swap_names_the_build_once() {
        let line = format!(
            "\ncodescout now runs {} (since {}, no /mcp needed); handles (@cmd_, @tool_, @bg_, \
             @file_, @ack_) and write approvals from before are gone.",
            &env!("CODESCOUT_GIT_SHA_FULL")[..9],
            hour_minute()
        );
        let tree = || json!({"path": "."});

        let (_dir, server) = make_server().await;
        let server = launched(server, Some(SWAPPED_AT));
        // Neither the launcher's question nor a protocol error is a tool result.
        answer(&server).await;
        let unknown = server.call_tool_by_name("no_such_tool", json!({})).await;
        assert!(unknown.is_err());
        let first = call(&server, "tree", tree()).await;
        assert_eq!(first.last(), Some(&line));
        assert_eq!(says_the_swap(&first), 1);
        assert_eq!(says_the_swap(&call(&server, "tree", tree()).await), 0);

        // A first result that is an error ends with it too.
        let (_dir, server) = make_server().await;
        let server = launched(server, Some(SWAPPED_AT));
        let refused = call(&server, "read_file", json!({"path": "no/such/file"})).await;
        assert!(refused[0].contains("error"), "{}", refused[0]);
        assert_eq!(refused.last(), Some(&line));
        assert_eq!(says_the_swap(&call(&server, "tree", tree()).await), 0);
    }

    /// The word of the launcher, as it sends it.
    fn word(served_before: bool, moved: Value) -> Option<Value> {
        Some(json!({"died_at": SWAPPED_AT, "served_before": served_before, "moved": moved}))
    }

    const END: &str = "codescout ended unexpectedly at ";

    /// How many blocks are refusals of a call in a lost project, and how many are the line.
    fn refusals_and_lines(answers: &[Vec<String>]) -> (usize, usize) {
        let refused = |answer: &&Vec<String>| answer[0].contains(END);
        let line = |block: &&String| block.trim_start().starts_with(END);
        (
            answers.iter().filter(refused).count(),
            answers.iter().flatten().filter(line).count(),
        )
    }

    #[tokio::test]
    async fn after_a_death_no_call_runs_in_the_default_project_until_one_is_chosen() {
        let (_dir, server) = make_server().await;
        let first = server.agent.project_root().await.unwrap();
        let other = tempfile::tempdir().unwrap();
        let other = other.path().canonicalize().unwrap();
        for (moved, names) in [
            (json!({"to": other}), other.display().to_string()),
            (json!("not_known"), "can have been another one".to_string()),
        ] {
            let taken = take_over(&server, word(false, moved)).await;
            assert_eq!(taken.unwrap(), json!({}));
            let write = |name: &str| json!({"path": name, "content": "x"});
            // Calls that a client sends at once are handled at once.
            let (one, two) = tokio::join!(
                call(&server, "create_file", write("one.txt")),
                call(&server, "create_file", write("two.txt")),
            );
            assert_eq!(refusals_and_lines(&[one.clone(), two.clone()]), (2, 1));
            for answer in [one, two] {
                assert!(answer[0].contains(&names), "{}", answer[0]);
                assert!(answer[0].contains(first.to_str().unwrap()), "{}", answer[0]);
            }
            assert!(!first.join("one.txt").exists() && !first.join("two.txt").exists());
            let status = call(&server, "workspace", json!({"action": "status"})).await;
            assert_eq!(refusals_and_lines(&[status]), (0, 0));
            assert_eq!(
                blockers(&server).await,
                ["no project was activated since codescout ended unexpectedly"]
            );
            // A pin names the project itself.
            let pinned = json!({"path": ".", "workspace": first});
            let pinned = call(&server, "tree", pinned).await;
            assert_eq!(refusals_and_lines(&[pinned]), (0, 0));

            let stay = json!({"action": "activate", "path": first});
            call(&server, "workspace", stay).await;
            let tree = call(&server, "tree", json!({"path": "."})).await;
            assert_eq!(refusals_and_lines(&[tree]), (0, 0));
            assert_eq!(blockers(&server).await, [""; 0]);
        }
    }

    /// The line takes the place of the one about the swap, which the agent has not read yet.
    #[tokio::test]
    async fn after_a_death_in_the_first_project_the_calls_run_and_the_line_is_true() {
        for (served_before, then) in [
            (false, "was started again"),
            (true, "the server from before the swap serves again"),
        ] {
            let (_dir, server) = make_server().await;
            let server = launched(server, Some(SWAPPED_AT));
            let params = json!({"died_at": SWAPPED_AT, "served_before": served_before});
            take_over(&server, Some(params)).await.unwrap();
            let first = call(&server, "tree", json!({"path": "."})).await;
            let line = format!(
                "\n{END}{} and {then}, now {}; handles (@cmd_, @tool_, @bg_, @file_, @ack_) and \
                 write approvals of the ended server are gone.",
                hour_minute(),
                &env!("CODESCOUT_GIT_SHA_FULL")[..9],
            );
            assert_eq!(first.last(), Some(&line));
            assert_eq!(says_the_swap(&first), 0);
            let later = call(&server, "tree", json!({"path": "."})).await;
            assert_eq!(refusals_and_lines(&[later]), (0, 0));
        }
    }

    /// It then serves, and the launcher refuses the calls that it held.
    #[tokio::test]
    async fn a_word_that_cannot_be_read_is_an_error() {
        let (_dir, server) = make_server().await;
        for params in [None, word(false, json!("to the left"))] {
            assert!(take_over(&server, params).await.is_err());
        }
    }

    /// Every call of such a server runs in its one project.
    #[tokio::test]
    async fn a_server_that_is_locked_to_a_project_loses_none() {
        let (_dir, server) = make_server().await;
        let root = server.agent.project_root().await.unwrap();
        let server = server.with_locked_project(root);
        take_over(&server, word(false, json!("not_known")))
            .await
            .unwrap();
        let tree = call(&server, "tree", json!({"path": "."})).await;
        assert_eq!(refusals_and_lines(&[tree]), (0, 1));
        assert_eq!(blockers(&server).await, [""; 0]);
    }

    #[tokio::test]
    async fn a_server_that_was_not_swapped_says_nothing() {
        let (_dir, server) = make_server().await;
        let server = launched(server, None);
        let tree = call(&server, "tree", json!({"path": "."})).await;
        assert_eq!(says_the_swap(&tree), 0);
        let gone = json!({"path": "@cmd_0000abcd"});
        let hint = hint_of(&server, "read_file", gone).await;
        assert_eq!(hint, ref_gone_hint("@cmd_0000abcd"));
    }

    #[tokio::test]
    async fn an_old_handle_after_a_swap_says_run_it_again() {
        let (_dir, server) = make_server().await;
        let server = launched(server, Some(SWAPPED_AT));
        let note = format!(
            "from before the swap to a new codescout at {}; run the command again. ",
            hour_minute()
        );
        // Made a minute ago, as an earlier server makes them.
        let old = format!(
            "{:08x}",
            (chrono::Utc::now().timestamp_millis() - 60_000) as u32
        );
        let run = |command: &str| ("run_command", json!({ "command": command }));
        let read = |path: &str| ("read_file", json!({ "path": path }));
        let handle = |kind: &str| format!("@{kind}_{old}");
        let calls = [
            run(&format!("cat {}", handle("cmd"))),
            run(&format!("cat {}.err", handle("cmd"))),
            run(&format!("cat {}", handle("tool"))),
            run(&format!("cat {}", handle("file"))),
            run(&format!("tail {}", handle("bg"))),
            run(&handle("ack")),
            read(&handle("cmd")),
            read(&handle("bg")),
            read(&handle("file")),
            ("grep", json!({"pattern": "x", "path": handle("tool")})),
            (
                "create_file",
                json!({"path": handle("ack"), "content": "x"}),
            ),
            ("create_file", json!({ "ack": handle("ack") })),
        ];
        for (tool, input) in calls {
            let hint = hint_of(&server, tool, input.clone()).await;
            // A file handle came from a read, so the way back is a read.
            let note = if input.to_string().contains("@file_") {
                note.replace("run the command", "read the file")
            } else {
                note.clone()
            };
            assert!(hint.starts_with(&note), "{tool} {input}: {hint}");
        }

        // A word that has not the form of a handle keeps the present hint.
        for word in ["@cmd_xyz", "@cmd_0000ABCD", "@tool_0000abcde"] {
            let hint = hint_of(&server, "read_file", read(word).1).await;
            assert_eq!(hint, ref_gone_hint(word));
        }

        // Nor is a handle that this server holds from before it, of whatever kind it is.
        let buffer = &server.output_buffer;
        let dangerous = buffer.store_dangerous("rm -rf x".into(), None, 1, false);
        let hint = hint_of(&server, "create_file", json!({ "ack": dangerous })).await;
        assert!(!hint.contains("before the swap"), "{hint}");
    }

    /// A server that a launcher started, with a marker that names a build of the bytes
    /// `marked`; the program that runs holds `this build`.
    async fn watched_server(marked: &str) -> (tempfile::TempDir, CodeScoutServer) {
        let (dir, server) = make_server().await;
        let write = |name: &str, bytes: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let program = write("running", "this build");
        let installed = write("installed", marked);
        let marker_path = dir.path().join("release.json");
        marker::write(&marker_path, &installed, "0123abcde").unwrap();
        let how = Launched {
            client_pid: std::process::id(),
            swapped_at: None,
        };
        let watch = ReleaseWatch::new(marker_path, program);
        (dir, server.with_launched(how, Some(watch)))
    }

    /// A tool context as a client of this name gets one: after the handshake that names it.
    async fn ctx_of(server: &CodeScoutServer, client: &str) -> ToolContext {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let (near, far) = tokio::io::duplex(65536);
        let serving = server.clone();
        let serving =
            tokio::spawn(async move { serving.serve(tokio::io::split(far)).await.unwrap() });
        let (read, mut write) = tokio::io::split(near);
        let hello = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": client, "version": "1"}}});
        write
            .write_all(format!("{hello}\n").as_bytes())
            .await
            .unwrap();
        let mut answer = String::new();
        BufReader::new(read).read_line(&mut answer).await.unwrap();
        let done = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        write
            .write_all(format!("{done}\n").as_bytes())
            .await
            .unwrap();
        let running = serving.await.unwrap();
        let mut ctx = shared_ctx(server);
        ctx.peer = Some(running.peer().clone());
        ctx
    }

    async fn release_for(server: &CodeScoutServer, client: &str) -> Option<Value> {
        let input = json!({"action": "status"});
        let ctx = ctx_of(server, client).await;
        let status = Workspace.call(input, &ctx).await.unwrap();
        status["server"].get("release_waiting").cloned()
    }

    async fn release_in_status(server: &CodeScoutServer) -> Option<Value> {
        release_for(server, "claude-code").await
    }

    /// The launcher swaps only under clients it knows: to another client the release never comes.
    #[tokio::test]
    async fn status_names_no_release_to_a_client_that_is_not_swapped() {
        let (_dir, server) = watched_server("the next build").await;
        assert_eq!(release_for(&server, "other-client").await, None);
        for client in ["claude-code", "antigravity-client", "codex-mcp-client"] {
            assert!(release_for(&server, client).await.is_some(), "{client}");
        }
    }

    #[tokio::test]
    async fn a_program_that_could_not_be_read_is_read_at_the_next_status() {
        let (dir, server) = watched_server("the next build").await;
        let program = dir.path().join("running");
        std::fs::remove_file(&program).unwrap();
        assert_eq!(release_in_status(&server).await, None);
        std::fs::write(&program, "this build").unwrap();
        assert!(release_in_status(&server).await.is_some());
    }

    #[tokio::test]
    async fn status_names_a_waiting_release_and_what_blocks_it() {
        let (_dir, server) = watched_server("the next build").await;
        let waiting =
            |blocked_by: &[&str]| Some(json!({"git_sha": "0123abcde", "blocked_by": blocked_by}));
        assert_eq!(release_in_status(&server).await, waiting(&[]));
        let job = start_job(&server);
        assert_eq!(release_in_status(&server).await, waiting(&[JOB]));
        end_job(&server, &job);
        let other = tempfile::tempdir().unwrap();
        let elsewhere = other.path().to_path_buf();
        server.agent.activate(elsewhere).await.unwrap();
        assert_eq!(release_in_status(&server).await, waiting(&[PROJECT]));
    }

    #[tokio::test]
    async fn status_is_silent_when_the_running_build_is_the_marked_one() {
        let (_dir, server) = watched_server("this build").await;
        assert_eq!(release_in_status(&server).await, None);

        // No marker, or a file that is none.
        let (dir, server) = watched_server("the next build").await;
        std::fs::write(dir.path().join("release.json"), "{}").unwrap();
        assert_eq!(release_in_status(&server).await, None);
        std::fs::remove_file(dir.path().join("release.json")).unwrap();
        assert_eq!(release_in_status(&server).await, None);

        // No launcher: no release comes by itself.
        let (_dir, server) = make_server().await;
        assert_eq!(release_in_status(&server).await, None);
    }

    /// Creates a Cargo workspace layout with a root crate and named sub-crates.
    fn make_workspace_dir(root: &Path, root_name: &str, members: &[&str]) -> PathBuf {
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            format!("[package]\nname = \"{root_name}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
        for member in members {
            let m = root.join(member);
            std::fs::create_dir_all(m.join("src")).unwrap();
            std::fs::write(
                m.join("Cargo.toml"),
                format!("[package]\nname = \"{member}\"\nversion = \"0.1.0\"\n"),
            )
            .unwrap();
            std::fs::write(m.join("note.txt"), format!("{root_name}/{member}")).unwrap();
        }
        root.canonicalize().unwrap()
    }

    #[tokio::test]
    async fn non_absolute_activation_is_refused_while_default_project_is_lost() {
        let dir = tempfile::tempdir().unwrap();
        let a_root = make_workspace_dir(&dir.path().join("a"), "a", &["api"]);
        let b_root = make_workspace_dir(&dir.path().join("b"), "b", &["api"]);
        let b_api = b_root.join("api").canonicalize().unwrap();
        let server = super::super::test_support::make_server_at(&a_root).await;

        let params = json!({
            "died_at": SWAPPED_AT,
            "served_before": false,
            "moved": {"to": b_api},
            "moved_workspace": b_root,
        });
        take_over(&server, Some(params)).await.unwrap();

        // Bare ids AND relative paths ("./api", "api/", ".\\api", ".") are all refused, leaving
        // the default project lost and the start project intact.
        for non_abs in ["api", "missing", "./api", "api/", ".\\api", "."] {
            let blocks = call(
                &server,
                "workspace",
                json!({"action": "activate", "path": non_abs}),
            )
            .await;
            let body: Value = serde_json::from_str(&blocks[0]).unwrap();
            let err = body["error"].as_str().unwrap();
            let hint = body["hint"].as_str().unwrap();
            assert!(
                err.contains(&format!("activating \"{non_abs}\" was refused")),
                "{non_abs}: {body}"
            );
            assert!(
                hint.contains(&format!("path=\"{}\"", b_api.display())),
                "{non_abs}: {body}"
            );
            assert!(
                hint.contains(&format!("path=\"{}\"", a_root.display())),
                "{non_abs}: {body}"
            );
            assert!(
                server.agent.default_is_lost(),
                "{non_abs} must not clear lost state"
            );
            assert_eq!(
                server.agent.project_root().await.as_deref(),
                Some(a_root.as_path())
            );
        }

        // An unrooted subagent calling `workspace(action="activate", ...)` with relative paths
        // (".", "api", "./api") is ALSO refused and must NOT pin itself to start workspace `a`.
        let subagent = "sess-1/sub-rel-activate";
        for non_abs in [".", "api", "./api", "src"] {
            let blocks = call(
                &server,
                "workspace",
                json!({
                    "action": "activate",
                    "path": non_abs,
                    "dev.codescout.mcp/agentId": subagent,
                }),
            )
            .await;
            let body: Value = serde_json::from_str(&blocks[0]).unwrap();
            let err = body["error"].as_str().unwrap();
            let hint = body["hint"].as_str().unwrap();
            assert!(
                err.contains(&format!("activating \"{non_abs}\" was refused")),
                "subagent {non_abs}: {body}"
            );
            assert!(hint.contains("workspace="), "subagent {non_abs}: {body}");
            assert!(
                !hint.contains("action=\"activate\""),
                "subagent {non_abs}: {body}"
            );
            assert_eq!(
                server.agent.principal_root(subagent).await,
                None,
                "subagent {non_abs} must not pin to start workspace"
            );
            assert!(server.agent.default_is_lost());
        }

        // Full path still recovers cleanly.
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": b_api}),
        )
        .await;
        assert!(!server.agent.default_is_lost());
        assert_eq!(
            server.agent.project_root().await.as_deref(),
            Some(b_api.as_path())
        );
    }

    #[tokio::test]
    async fn relative_workspace_pin_is_refused_while_default_project_is_lost() {
        let dir = tempfile::tempdir().unwrap();
        let a_root = make_workspace_dir(&dir.path().join("a"), "a", &["api"]);
        let b_root = make_workspace_dir(&dir.path().join("b"), "b", &["api"]);
        std::fs::write(b_root.join("note.txt"), "from-b-root").unwrap();
        let b_api = b_root.join("api").canonicalize().unwrap();
        let server = super::super::test_support::make_server_at(&a_root).await;

        let params = json!({
            "died_at": SWAPPED_AT,
            "served_before": false,
            "moved": {"to": b_api},
            "moved_workspace": b_root,
        });
        take_over(&server, Some(params)).await.unwrap();

        // 1. Relative `workspace=` pin on normal tools (`read_file`, `create_file`) is refused
        //    and creates no file in start workspace `a`, leaving `default_is_lost()` true.
        for rel_ws in [".", "./api", "api"] {
            let read = call(
                &server,
                "read_file",
                json!({"path": "note.txt", "workspace": rel_ws}),
            )
            .await;
            let body: Value = serde_json::from_str(&read[0]).unwrap();
            assert!(
                body["error"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("workspace=\"{rel_ws}\" was refused")),
                "read {rel_ws}: {body}"
            );
            let write = call(
                &server,
                "create_file",
                json!({"path": "stray.txt", "content": "x", "workspace": rel_ws}),
            )
            .await;
            let wbody: Value = serde_json::from_str(&write[0]).unwrap();
            assert!(
                wbody["error"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("workspace=\"{rel_ws}\" was refused")),
                "write {rel_ws}: {wbody}"
            );
            assert!(!a_root.join("stray.txt").exists());
            assert!(server.agent.default_is_lost());
        }

        // Absolute `workspace=` pin succeeds while leaving `default_is_lost()` true.
        let abs_read = call(
            &server,
            "read_file",
            json!({"path": "note.txt", "workspace": b_root}),
        )
        .await;
        assert!(abs_read[0].contains("from-b-root"), "{}", abs_read[0]);
        assert!(server.agent.default_is_lost());

        // 2. Unrooted subagent passing relative `workspace="."` on `workspace(action="activate")`
        //    is refused and does NOT pin itself to start workspace `a`.
        let subagent = "sess-1/sub-rel-pin";
        let sub_refused = call(
            &server,
            "workspace",
            json!({
                "action": "activate",
                "path": ".",
                "workspace": ".",
                "dev.codescout.mcp/agentId": subagent,
            }),
        )
        .await;
        let sbody: Value = serde_json::from_str(&sub_refused[0]).unwrap();
        assert!(
            sbody["error"]
                .as_str()
                .unwrap()
                .contains("workspace=\".\" was refused"),
            "{sbody}"
        );
        assert!(
            sbody["hint"].as_str().unwrap().contains("workspace="),
            "{sbody}"
        );
        assert_eq!(server.agent.principal_root(subagent).await, None);
        assert!(server.agent.default_is_lost());

        // Absolute `workspace="/b"` pin on subagent `activate(path=".", workspace="/b")` succeeds,
        // pins the subagent to `/b` (not `/a`), and keeps `default_is_lost()` true.
        let sub_ok = call(
            &server,
            "workspace",
            json!({
                "action": "activate",
                "path": ".",
                "workspace": b_root,
                "dev.codescout.mcp/agentId": subagent,
            }),
        )
        .await;
        assert!(!sub_ok[0].contains("\"error\""), "{}", sub_ok[0]);
        assert_eq!(
            server.agent.principal_root(subagent).await.as_deref(),
            Some(b_root.as_path())
        );
        assert!(server.agent.default_is_lost());
    }

    #[tokio::test]
    async fn activating_lost_member_by_full_path_restores_parent_workspace_and_memories() {
        let dir = tempfile::tempdir().unwrap();
        let a_root = make_workspace_dir(&dir.path().join("a"), "a", &["sub"]);
        let b_root = make_workspace_dir(&dir.path().join("b"), "b", &["api", "web"]);
        let c_root = make_workspace_dir(&dir.path().join("c"), "c", &[]);
        let a_sub = a_root.join("sub").canonicalize().unwrap();
        let b_api = b_root.join("api").canonicalize().unwrap();

        // Seed a workspace-scoped memory for member `api` of workspace `b` (the real location
        // `Workspace::memory_dir_for_project` uses, NOT `b/api/.codescout/memories`).
        let ws_mem_dir = b_root.join(".codescout/projects/api/memories");
        std::fs::create_dir_all(&ws_mem_dir).unwrap();
        std::fs::write(ws_mem_dir.join("arch.md"), "api workspace memory").unwrap();

        let server = super::super::test_support::make_server_at(&a_root).await;
        let took_b_api = || {
            Some(json!({
                "died_at": SWAPPED_AT,
                "served_before": false,
                "moved": {"to": b_api},
                "moved_workspace": b_root,
            }))
        };

        // 1. Following the refusal hint (`path="/b/api"`) restores workspace `/b` focused on `api`.
        take_over(&server, took_b_api()).await.unwrap();
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": b_api}),
        )
        .await;
        assert!(!server.agent.default_is_lost());
        assert_eq!(
            server.agent.default_workspace_root().await.as_deref(),
            Some(b_root.as_path())
        );
        assert_eq!(
            server.agent.project_root().await.as_deref(),
            Some(b_api.as_path())
        );
        let mem_dir = server
            .agent
            .with_project(|p| Ok(p.memory.dir().to_path_buf()))
            .await
            .unwrap();
        assert_eq!(mem_dir, ws_mem_dir);
        assert!(
            !b_api.join(".codescout/memories").exists(),
            "must not create standalone member memory dir"
        );
        // The slot keeps both moved and moved_workspace.
        let slot_path = server.rendezvous.lock().path().unwrap().to_path_buf();
        let slot: Value =
            serde_json::from_str(&std::fs::read_to_string(slot_path).unwrap()).unwrap();
        assert_eq!(slot["moved"], json!({"to": b_api}));
        assert_eq!(slot["moved_workspace"], json!(b_root));

        // 2. Activating `/b` directly stays at `/b` root (NOT member `api`).
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": a_root}),
        )
        .await;
        take_over(&server, took_b_api()).await.unwrap();
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": b_root}),
        )
        .await;
        assert!(!server.agent.default_is_lost());
        assert_eq!(
            server.agent.project_root().await.as_deref(),
            Some(b_root.as_path())
        );

        // 3. Activating `/a` (start project) or `/c` (third project) clears lost and focuses them.
        for target in [&a_root, &c_root] {
            take_over(&server, took_b_api()).await.unwrap();
            call(
                &server,
                "workspace",
                json!({"action": "activate", "path": target}),
            )
            .await;
            assert!(!server.agent.default_is_lost());
            assert_eq!(
                server.agent.project_root().await.as_deref(),
                Some(target.as_path())
            );
        }

        // 4. Member of start workspace (`/a/sub`) restores focus within `/a` with workspace memories.
        let a_sub_mem = a_root.join(".codescout/projects/sub/memories");
        std::fs::create_dir_all(&a_sub_mem).unwrap();
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": a_root}),
        )
        .await;
        take_over(
            &server,
            Some(json!({
                "died_at": SWAPPED_AT,
                "served_before": false,
                "moved": {"to": a_sub},
                "moved_workspace": a_root,
            })),
        )
        .await
        .unwrap();
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": a_sub}),
        )
        .await;
        assert!(!server.agent.default_is_lost());
        assert_eq!(
            server.agent.default_workspace_root().await.as_deref(),
            Some(a_root.as_path())
        );
        assert_eq!(
            server.agent.project_root().await.as_deref(),
            Some(a_sub.as_path())
        );
        let a_mem_dir = server
            .agent
            .with_project(|p| Ok(p.memory.dir().to_path_buf()))
            .await
            .unwrap();
        assert_eq!(a_mem_dir, a_sub_mem);

        // 5. If the lost member no longer exists, activating it errors and leaves default lost.
        let gone_api = b_root.join("gone_api");
        take_over(
            &server,
            Some(json!({
                "died_at": SWAPPED_AT,
                "served_before": false,
                "moved": {"to": gone_api},
                "moved_workspace": b_root,
            })),
        )
        .await
        .unwrap();
        let missing = call(
            &server,
            "workspace",
            json!({"action": "activate", "path": gone_api}),
        )
        .await;
        assert!(missing[0].contains("not a directory"), "{}", missing[0]);
        assert!(server.agent.default_is_lost());

        // 6. Parent workspace error (e.g. corrupt `/b/.codescout/project.toml`) propagates and
        // leaves default lost instead of silently opening `/b/api` standalone.
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": a_root}),
        )
        .await;
        let b_toml_dir = b_root.join(".codescout");
        std::fs::create_dir_all(&b_toml_dir).unwrap();
        let b_toml = b_toml_dir.join("project.toml");
        std::fs::write(&b_toml, "not valid toml = [[[").unwrap();
        take_over(&server, took_b_api()).await.unwrap();
        let err_res = server
            .call_tool_by_name("workspace", json!({"action": "activate", "path": b_api}))
            .await
            .unwrap();
        let err_text = err_res.content[0].as_text().unwrap().text.clone();
        assert!(
            err_text.contains(&b_toml.display().to_string())
                && err_text.contains("could not be loaded"),
            "expected parent project.toml load error, got: {err_res:?}"
        );
        assert!(
            server.agent.default_is_lost(),
            "parent workspace load error must keep default lost"
        );
        assert_eq!(
            server.agent.default_workspace_root().await.as_deref(),
            Some(a_root.as_path())
        );
        std::fs::remove_file(&b_toml).unwrap();

        // 7. When parent workspace `/b` loads cleanly but no longer lists `api` as a member
        // (`Ok(false)`), activation falls back to standalone `/b/api` and notes it in the response.
        let b_ws_toml = b_toml_dir.join("workspace.toml");
        std::fs::write(
            &b_ws_toml,
            "exclude_projects = [\"api\"]\n\n[workspace]\nname = \"b\"\n",
        )
        .unwrap();
        take_over(&server, took_b_api()).await.unwrap();
        let fallback = call(
            &server,
            "workspace",
            json!({"action": "activate", "path": b_api}),
        )
        .await;
        assert!(!server.agent.default_is_lost());
        assert_eq!(
            server.agent.default_workspace_root().await.as_deref(),
            Some(b_api.as_path())
        );
        assert!(
            fallback[0].contains("workspace_restore_note:")
                && fallback[0].contains("no longer lists")
                && fallback[0].contains("standalone"),
            "expected standalone fallback note in activation text, got:\n{}",
            fallback[0]
        );
        // Compact overflow summary also surfaces `workspace_restore_note` (M4).
        let compact = Workspace
            .format_compact(&json!({
                "project": "api",
                "moved": "every caller",
                "memories": [],
                "index": {"status": "not_indexed"},
                "workspace_restore_note": "Previous parent workspace '/b' no longer lists '/b/api' as a member; opened as a standalone project.",
            }))
            .unwrap();
        assert!(
            compact.contains("⚠ Previous parent workspace '/b' no longer lists '/b/api'"),
            "compact summary must include workspace_restore_note: {compact}"
        );
        std::fs::remove_file(&b_ws_toml).unwrap();
    }

    /// M1: When lost workspace B is nested inside start workspace A (e.g. `/A/B/api`),
    /// `lost_member_workspace` must win over `focus_target` so workspace B is restored instead of
    /// matching `/A/B/api` as a member of A.
    #[tokio::test]
    async fn nested_lost_workspace_member_restores_inner_workspace_not_outer_start() {
        let dir = tempfile::tempdir().unwrap();
        let a_root = make_workspace_dir(&dir.path().join("a"), "a", &[]);
        // Nest workspace `b` (with member `api`) inside `a`, with a distinct language or manifest
        // so `a` discovers `a/b` or `a/b/api`. Using a python root in `a` and rust in `a/b/api`
        // guarantees `a` discovers `a/b/api` as a member if not skipped!
        let nested_b = a_root.join("b");
        let nested_api = nested_b.join("api");
        std::fs::create_dir_all(nested_api.join("src")).unwrap();
        std::fs::write(
            nested_b.join("pyproject.toml"),
            "[project]\nname = \"b\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::write(
            nested_api.join("Cargo.toml"),
            "[package]\nname = \"api\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        let nested_b = nested_b.canonicalize().unwrap();
        let nested_api = nested_api.canonicalize().unwrap();
        let nested_mem = nested_b.join(".codescout/projects/api/memories");
        std::fs::create_dir_all(&nested_mem).unwrap();

        let server = super::super::test_support::make_server_at(&a_root).await;
        take_over(
            &server,
            Some(json!({
                "died_at": SWAPPED_AT,
                "served_before": false,
                "moved": {"to": nested_api},
                "moved_workspace": nested_b,
            })),
        )
        .await
        .unwrap();

        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": nested_api}),
        )
        .await;
        assert!(!server.agent.default_is_lost());
        assert_eq!(
            server.agent.default_workspace_root().await.as_deref(),
            Some(nested_b.as_path()),
            "must restore nested workspace B, not focus inside outer start workspace A"
        );
        assert_eq!(
            server.agent.project_root().await.as_deref(),
            Some(nested_api.as_path())
        );
        let mem_dir = server
            .agent
            .with_project(|p| Ok(p.memory.dir().to_path_buf()))
            .await
            .unwrap();
        assert_eq!(mem_dir, nested_mem);
    }

    #[tokio::test]
    async fn subagent_without_root_is_refused_with_workspace_pin_hint_while_lost() {
        let dir = tempfile::tempdir().unwrap();
        let a_root = make_workspace_dir(&dir.path().join("a"), "a", &["sub"]);
        let b_root = make_workspace_dir(&dir.path().join("b"), "b", &[]);
        std::fs::write(b_root.join("note.txt"), "from-b").unwrap();
        let a_sub = a_root.join("sub").canonicalize().unwrap();
        let server = super::super::test_support::make_server_at(&a_root).await;

        let subagent = "sess-1/sub-without-root";
        for (moved, ws, pin_target, expected_note) in [
            (
                json!({"to": a_sub}),
                Some(a_root.clone()),
                a_sub.clone(),
                "a/sub",
            ),
            (json!({"to": b_root}), None, b_root.clone(), "from-b"),
            (json!("not_known"), None, b_root.clone(), "from-b"),
        ] {
            let mut params = json!({
                "died_at": SWAPPED_AT,
                "served_before": false,
                "moved": moved,
            });
            if let Some(ws) = ws {
                params["moved_workspace"] = json!(ws);
            }
            take_over(&server, Some(params)).await.unwrap();

            // Two consecutive unpinned calls from the subagent are BOTH refused (proving
            // `keep_first_root` did not pin the subagent to the wrong start workspace on call 1).
            for attempt in 0..2 {
                let blocks = call(
                    &server,
                    "read_file",
                    json!({
                        "path": "note.txt",
                        "dev.codescout.mcp/agentId": subagent,
                    }),
                )
                .await;
                let body: Value = serde_json::from_str(&blocks[0]).unwrap();
                let hint = body["hint"].as_str().unwrap();
                assert!(
                    body["error"].as_str().unwrap().contains(END),
                    "attempt {attempt}: {body}"
                );
                assert!(
                    hint.contains("workspace="),
                    "attempt {attempt}: hint must name workspace=: {hint}"
                );
                assert!(
                    !hint.contains("action=\"activate\""),
                    "attempt {attempt}: subagent must not be told to activate: {hint}"
                );
                assert_eq!(
                    server.agent.principal_root(subagent).await,
                    None,
                    "attempt {attempt}: subagent must not be pinned to start workspace while lost"
                );
            }

            // Pinning with `workspace=<path>` succeeds and leaves `default_is_lost()` true.
            let pinned = call(
                &server,
                "read_file",
                json!({
                    "path": "note.txt",
                    "workspace": pin_target,
                    "dev.codescout.mcp/agentId": subagent,
                }),
            )
            .await;
            assert!(
                pinned[0].contains(expected_note),
                "expected {expected_note} in {}",
                pinned[0]
            );
            assert!(
                server.agent.default_is_lost(),
                "a subagent's pinned call must not clear lost_default"
            );
        }
    }

    #[tokio::test]
    async fn read_and_list_resources_are_gated_while_default_project_is_lost() {
        let (_dir, server) = make_server().await;
        let first = server.agent.project_root().await.unwrap();
        let other = tempfile::tempdir().unwrap();
        let other = other.path().canonicalize().unwrap();

        // Precondition: listing and reading work before any death.
        assert!(server.list_resources_inner().await.is_ok());
        assert!(server
            .read_resource_inner("project://summary")
            .await
            .is_ok());
        assert!(server
            .read_resource_inner("doc://progressive-disclosure")
            .await
            .is_ok());

        take_over(&server, word(false, json!({"to": other})))
            .await
            .unwrap();

        // Project-dependent reads and `resources/list` are refused while default is lost.
        for err in [
            server
                .read_resource_inner("project://summary")
                .await
                .expect_err("project://summary must be refused while lost"),
            server
                .read_resource_inner("memory://anything")
                .await
                .expect_err("memory:// must be refused while lost"),
            server
                .list_resources_inner()
                .await
                .expect_err("resources/list must be refused while lost"),
        ] {
            assert_eq!(err.code, rmcp::model::ErrorCode(-32000));
            assert!(err.message.contains(END), "{}", err.message);
            assert!(
                err.message.contains(&other.display().to_string()),
                "{}",
                err.message
            );
            assert!(
                err.message.contains("workspace(action=\"activate\""),
                "{}",
                err.message
            );
        }

        // Static `doc://` guides are project-independent and stay readable while lost.
        assert!(server
            .read_resource_inner("doc://progressive-disclosure")
            .await
            .is_ok());

        // Activating restores `resources/list` and project-dependent `resources/read`.
        call(
            &server,
            "workspace",
            json!({"action": "activate", "path": first}),
        )
        .await;
        assert!(server.list_resources_inner().await.is_ok());
        assert!(server
            .read_resource_inner("project://summary")
            .await
            .is_ok());
    }
}
