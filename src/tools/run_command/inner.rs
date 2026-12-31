//! Core command execution logic for run_command.

use std::path::Path;

use serde_json::{json, Value};

use super::super::ToolContext;
use super::output::{handle_successful_output_with, LateKeys};
use crate::error::RecoverableError;
use crate::tools::output_buffer::{BackgroundJob, JobState};
use crate::util::redact::redact_credentials;

/// RAII guard: deletes a named temp file when dropped.
pub(crate) struct TmpfileGuard(pub(crate) String);

impl Drop for TmpfileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// RAII guard: aborts a spawned task when dropped.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// How long the processes of a group have to end after `SIGTERM` before they get `SIGKILL`.
///
/// Why not `SIGKILL` at once: git removes its lock files from a `SIGTERM` handler and cannot from
/// `SIGKILL`. A `git commit` killed while its pre-commit hook runs leaves `.git/index.lock`, and
/// every later git write in the checkout then fails until someone deletes it. Measured with git
/// 2.56.1: `SIGTERM` leaves no lock file, `SIGKILL` leaves two
/// (`docs/issues/archive/2026-11-19-a-run-command-timeout-sigkills-a-git-commit-and-leaves-index-lock-that-blocks-every-later-git-write.md`).
/// Two seconds is long enough for a handler and short enough that a process which ignores
/// `SIGTERM` does not outlive its call by much. The escalation runs on a thread of this process:
/// if the server exits inside the grace, a group that ignores `SIGTERM` is not killed.
#[cfg(unix)]
pub(super) const KILL_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// The grace of a `git worktree add`: on `SIGTERM` git deletes the folder it was filling, thousands
/// of files, and on a loaded machine that takes longer than [`KILL_GRACE`]. A `SIGKILL` in the middle
/// leaves files with no working link to the repository, and a build started there takes the main
/// checkout above it. Git ends when it is done, so only a git that hangs waits this long.
#[cfg(unix)]
const WORKTREE_ADD_GRACE: std::time::Duration = std::time::Duration::from_secs(60);

/// True for a command that names `git worktree add`, wherever it stands in it.
fn adds_a_worktree(command: &str) -> bool {
    static RE: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\bgit\b[^\n;|&]*\bworktree\s+add\b").ok())
        .as_ref()
        .is_some_and(|re| re.is_match(command))
}

/// The time the processes of `command` get between `SIGTERM` and `SIGKILL`.
#[cfg(unix)]
fn kill_grace(command: &str) -> std::time::Duration {
    if adds_a_worktree(command) {
        WORKTREE_ADD_GRACE
    } else {
        KILL_GRACE
    }
}

/// Stop a whole process group: `SIGTERM` now, `SIGKILL` after `grace` to whatever is still
/// there. Returns at once; the escalation runs on its own thread, because the caller is a `Drop`
/// that must not block an executor thread for the grace.
///
/// The thread polls `killpg(pgid, 0)` and ends as soon as the group is gone, so `SIGKILL` is sent
/// only while a member is alive. A process group id is not reused while a member exists, so that
/// `SIGKILL` cannot reach another group.
#[cfg(unix)]
pub(super) fn terminate_group(pgid: i32, grace: std::time::Duration) {
    // SAFETY: pgid was created with process_group(0), so it names a group this server started;
    // signalling it is safe, and a group that is already gone makes killpg return ESRCH.
    unsafe { libc::killpg(pgid, libc::SIGTERM) };
    // `thread::spawn` panics when the OS refuses a thread (task limit), and a release build aborts
    // on panic: a `Drop` must not use it. Built with `Builder`, a refusal falls back to the old
    // behaviour, `SIGKILL` now, which gives up the grace but never takes the server down.
    let escalate = move || {
        let deadline = std::time::Instant::now() + grace;
        while std::time::Instant::now() < deadline {
            // SAFETY: signal 0 only tests that the group exists.
            if unsafe { libc::killpg(pgid, 0) } != 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // SAFETY: as above; this is the escalation for a group that ignored SIGTERM.
        unsafe { libc::killpg(pgid, libc::SIGKILL) };
    };
    if std::thread::Builder::new()
        .name("kill-grace".into())
        .spawn(escalate)
        .is_err()
    {
        // SAFETY: as above.
        unsafe { libc::killpg(pgid, libc::SIGKILL) };
    }
}

/// RAII guard: stops a whole process group when dropped ([`terminate_group`]: `SIGTERM`, then
/// `SIGKILL` after a grace), unless disarmed by setting it to `None` once the child was waited on
/// to completion. It is the only thing that stops the child on cancellation or timeout: the
/// foreground child is spawned without `kill_on_drop`, which would SIGKILL the leader ahead of the
/// group's SIGTERM, and it reaps the pipeline as well as the shell.
#[cfg(unix)]
pub(super) struct PgidKillGuard(pub(super) Option<i32>, pub(super) std::time::Duration);

#[cfg(unix)]
impl Drop for PgidKillGuard {
    fn drop(&mut self) {
        if let Some(pgid) = self.0 {
            terminate_group(pgid, self.1);
        }
    }
}

/// Why a `cwd` gives no working directory.
enum BadCwd {
    Unreadable(std::io::Error),
    /// The canonical folder, outside the project and the temp folder.
    Escapes(std::path::PathBuf),
}

/// The canonical folder that `rel` names, when a command may start there.
fn contained_cwd(root: &Path, rel: &str) -> Result<std::path::PathBuf, BadCwd> {
    let canonical = root.join(rel).canonicalize().map_err(BadCwd::Unreadable)?;
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let tmp = crate::platform::temp_dir();
    let canonical_tmp = tmp.canonicalize().unwrap_or(tmp);
    if canonical.starts_with(canonical_root) || canonical.starts_with(canonical_tmp) {
        Ok(canonical)
    } else {
        Err(BadCwd::Escapes(canonical))
    }
}

const CWD_WITHIN: &str = "The cwd must be a subdirectory within the project, or a path under the \
                          platform temp directory.";

/// The hint for a `cwd` at `dir`, outside the project: the call that runs there. In a repository
/// that is a `workspace` pin on its top level. Outside one, or when that top holds the home folder,
/// it is a leading `cd`, because a pin makes a project of its folder. A `--locked-project` server
/// ignores the pin and gets neither.
pub(super) fn outside_project_hint(dir: &Path) -> String {
    if crate::tools::invocation_context::locked_project_root().is_some() || !dir.is_dir() {
        return CWD_WITHIN.to_string();
    }
    let home = crate::platform::resolved_home_dir().and_then(|h| h.canonicalize().ok());
    let top = git2::Repository::discover(dir)
        .ok()
        .and_then(|repo| repo.workdir().and_then(|w| w.canonicalize().ok()))
        .filter(|top| !home.as_ref().is_some_and(|home| home.starts_with(top)));
    let quoted = |path: &Path| json!(crate::util::fs::to_forward_slash(path)).to_string();
    if let Some((top, below)) = top
        .as_deref()
        .and_then(|top| Some((top, dir.strip_prefix(top).ok()?)))
    {
        let cwd = if below.as_os_str().is_empty() {
            "no cwd".to_string()
        } else {
            format!("cwd={}", quoted(below))
        };
        return format!("Run it there: pass workspace={} and {cwd}.", quoted(top));
    }
    match crate::util::text::shell_quote(&crate::util::fs::to_forward_slash(dir)) {
        Some(word) => format!("Start the command with `cd {word} &&` and pass no cwd."),
        None => CWD_WITHIN.to_string(),
    }
}

/// Resolve `cwd_param` against `root` and enforce containment (project root or platform temp dir).
/// Shared by both the non-interactive (`inner.rs`) and interactive (`interactive.rs`) paths.
pub(super) fn resolve_work_dir(
    root: &Path,
    cwd_param: Option<&str>,
) -> anyhow::Result<std::path::PathBuf> {
    let Some(rel) = cwd_param else {
        return Ok(root.to_path_buf());
    };
    contained_cwd(root, rel).map_err(|bad| match bad {
        BadCwd::Unreadable(e) => RecoverableError::with_hint(
            format!("cwd '{}' is not a valid directory: {}", rel, e),
            "Provide a relative path to an existing subdirectory of the project.",
        )
        .into(),
        BadCwd::Escapes(dir) => RecoverableError::with_hint(
            format!("cwd '{}' escapes project root", rel),
            outside_project_hint(&dir),
        )
        .into(),
    })
}

/// Enforce `security.shell_command_mode` (`"disabled"` and unknown modes are refused).
/// Shared by both the non-interactive (`inner.rs`) and interactive (`interactive.rs`) paths.
pub(super) fn check_shell_command_mode(
    security: &crate::util::path_security::PathSecurityConfig,
) -> anyhow::Result<()> {
    match security.shell_command_mode.as_str() {
        "disabled" => Err(RecoverableError::with_hint(
            "shell commands are disabled",
            format!(
                "Set security.shell_command_mode = \"warn\" or \"unrestricted\" in \
                 .codescout/project.toml. {}",
                crate::config::project::CONFIG_IS_CACHED_REMEDY
            ),
        )
        .into()),
        "unrestricted" | "warn" | "" => Ok(()),
        other => Err(RecoverableError::with_hint(
            format!("unknown shell_command_mode: '{}'", other),
            "Use \"warn\", \"unrestricted\", or \"disabled\".",
        )
        .into()),
    }
}

/// Refuse a command that would work in a half-made worktree ([`half_made_worktree`]): in `work_dir`,
/// or in the folder its leading `cd`s enter. A folder that cannot be told refuses nothing.
///
/// [`half_made_worktree`]: crate::util::half_made_worktree::half_made_worktree
fn refuse_half_made_worktree(
    command: &str,
    work_dir: &Path,
    interactive: bool,
) -> anyhow::Result<()> {
    let Some(half) = crate::util::path_security::opening_dir(command, work_dir)
        .and_then(|dir| dir.canonicalize().ok())
        .and_then(|dir| crate::util::half_made_worktree::half_made_worktree(&dir))
    else {
        return Ok(());
    };
    let half = half.display();
    let override_hint = if interactive {
        "To run the command there as it is, use the non-interactive path with \
         acknowledge_risk=true."
    } else {
        "acknowledge_risk=true runs the command there as it is."
    };
    Err(RecoverableError::with_hint(
        format!(
            "{half} is no working git worktree (a `git worktree add` cut short leaves such a \
             folder): a command there can act on the main checkout above it"
        ),
        format!(
            "From the main checkout, look at what the folder holds (`ls -A {half}`). Only if none of \
             it is somebody's work, delete it and make the worktree again with timeout_secs=170. \
             {override_hint}"
        ),
    )
    .into())
}

/// Enforce the half-made worktree gate for `command` starting in `cwd_param` under `root`.
/// An unreadable or escaping `cwd` is skipped here so [`resolve_work_dir`] reports its own
/// refusal. Shared by both the non-interactive (`inner.rs`) and interactive (`interactive.rs`)
/// paths; `interactive` selects the hint wording because interactive mode does not accept
/// `acknowledge_risk`.
pub(super) fn check_half_made_worktree(
    command: &str,
    root: &Path,
    cwd_param: Option<&str>,
    interactive: bool,
) -> anyhow::Result<()> {
    let work_dir = match cwd_param {
        Some(rel) => contained_cwd(root, rel).ok(),
        None => Some(root.to_path_buf()),
    };
    if let Some(work_dir) = work_dir {
        refuse_half_made_worktree(command, &work_dir, interactive)?;
    }
    Ok(())
}

/// The hint of a command that ran past `timeout_secs`. It names a higher limit only when the next
/// call may ask for it: `foreground_cut_refusal` refuses more than a client's limit, and the parser
/// takes more than `MAX_TIMEOUT_SECS` for milliseconds. It also serves the wait that
/// `subagent_start_hint` names, which must stay in the foreground. So must a buffer query, which
/// `run_in_background` refuses.
pub(super) fn timeout_hint(
    command: &str,
    timeout_secs: u64,
    client: Option<&str>,
    buffer_only: bool,
) -> String {
    let limit_secs =
        super::client_cut(client).map_or(super::MAX_TIMEOUT_SECS, |cut| cut.limit_secs);
    let next = (timeout_secs < limit_secs)
        .then(|| timeout_secs.saturating_mul(3).max(300).min(limit_secs));
    // The wait of `subagent_start_hint` is not `buffer_only`: its `2>/dev/null` is a path.
    if buffer_only || command.starts_with("while kill -0 ") {
        let raise = next.map_or_else(String::new, |next| {
            format!(", or pass a higher timeout_secs (try {next}s)")
        });
        return format!(
            "Command exceeded {timeout_secs}s. It reads a buffer or a job, so keep it in the \
             foreground: narrow the query, run a slow part without the @ref, bound a follow \
             (`timeout 10 tail -f ...`){raise}. If this was a wait for a running job, send the same \
             wait again."
        );
    }
    match (classify_slow_command(command), next) {
        (Some(label), Some(next)) => format!(
            "Looks like a {label} command (long-running by nature). \
             Two options: (1) re-run with run_in_background: true — returns \
             immediately, output streams to a log file you can tail/grep; \
             (2) re-run with a higher timeout_secs (current: {timeout_secs}s; \
             try {next}s). If the command launches background processes \
             (with &), prefer run_in_background — shell & leaves them holding \
             the stdout pipe open."
        ),
        (Some(label), None) => format!(
            "Looks like a {label} command (long-running by nature). Re-run with \
             run_in_background: true — returns immediately, output streams to a log file you can \
             tail/grep. No longer foreground call is possible here. If this was a wait for a \
             running job, send the same wait again."
        ),
        (None, next) => {
            let slow = match next {
                Some(next) => format!("pass a higher timeout_secs (try {next}s)."),
                None => "use it too: no longer foreground call is possible here. If this was a wait for \
                         a running job, send the same wait again."
                    .to_string(),
            };
            format!(
                "Command exceeded {timeout_secs}s. If it launches background \
                 processes (e.g. with &), use run_in_background: true — shell & \
                 leaves background processes holding the stdout pipe open, so \
                 output() never gets EOF. run_in_background spawns via a log file \
                 instead and returns immediately. For genuinely slow commands, {slow}"
            )
        }
    }
}

/// The start hint for a subagent, which no wake reaches: the companion's wake hooks exit when their
/// input names an agent, its Codex intake takes only a root, and agy has no such hook.
///
/// `job_pid` is `None` when a shell cannot wait on the job; the text then offers a timed snapshot
/// and says so. `limit_secs` is the longest foreground call the client lets finish (`CLIENT_CUTS`).
/// It is `None` for each client outside that table; in Claude Code, the heartbeat of the call keeps
/// it alive.
pub(super) fn subagent_start_hint(
    ref_id: &str,
    job_pid: Option<u32>,
    limit_secs: Option<u64>,
) -> String {
    // `kill -0` and not `tail --pid`, which only GNU has. The handle in the same command puts the
    // job's state in `jobs`.
    let read = match job_pid {
        Some(pid) => {
            let timeout = limit_secs.map_or_else(
                || "<more than the job still needs>".to_string(),
                |limit| limit.to_string(),
            );
            format!(
                "When you need its result, wait in the foreground: run_command(\"while kill -0 {pid} \
                 2>/dev/null; do sleep 1; done; tail -50 {ref_id}\", timeout_secs={timeout}) returns \
                 the end of its output, and its state in `jobs`. If that wait times out, the job \
                 still runs: send the same wait again."
            )
        }
        None => format!(
            "No command here can wait for its end. run_command(\"sleep 45; tail -50 {ref_id}\") \
             returns, after 45 s, the output so far, and its state in `jobs`: repeat it while the \
             state is `running`."
        ),
    };
    let next = match limit_secs {
        None => "Next time, run a long command in the foreground with timeout_secs, without \
                 run_in_background."
            .to_string(),
        Some(limit) => format!(
            "Next time, run a command that needs at most {limit} s in the foreground with \
             timeout_secs, without run_in_background; this client cuts a longer call."
        ),
    };
    format!(
        "Started; outcome not yet observed. No wake message reaches a subagent: do not end your turn \
         to wait for this job, and do not start it again. {read} {next}"
    )
}

/// Spawn a detached background command and return immediately.
///
/// **The `Child` is handed to a supervisor task rather than dropped, and that is
/// the whole point.** Dropping it (as this function did until 2026-09-15) gives
/// the process to tokio's orphan reaper and discards its exit status with it —
/// there is no other channel that status exists on, which is why "just record
/// the exit code" was never a smaller change than this one.
///
/// **No warm-up window.** This used to sleep 5s to scrape an early log tail,
/// which bought a preview at the cost of emitting `Process running.` *after* a
/// fast command had already exited — a claim about current state made at the one
/// moment it could be false. Returning immediately makes the running state true
/// by construction at emit time; the outcome arrives later, through the envelope
/// of any command that names the handle (`OutputBuffer::job_states_in`).
///
/// docs/issues/archive/2026-09-13-background-command-loses-terminal-status.md
/// docs/research/2026-09-13-architecture-boundary-measurement.md — slice 1
async fn spawn_background_command(
    resolved_command: &str,
    work_dir: &Path,
    ctx: &ToolContext,
) -> anyhow::Result<Value> {
    use crate::tools::job_record::{record_path, write_record, JobRecord};

    // The capture a foreground pipe gets (`inject_tee_in`, one splice for both paths): the log
    // holds the filter's output, and the capture file the producer's own stream, stored as an
    // `@cmd_*` handle when the job ends. A command the splice does not serve runs as written.
    let TeeInjection {
        command: effective_command,
        capture,
        skipped: tee_skipped,
        producer_status,
        tee_stop,
        ..
    } = inject_tee_in(resolved_command, false, &tee_dir(), true)?;

    let log_tmp = tempfile::Builder::new()
        .prefix("codescout-bg-")
        .suffix(".log")
        .tempfile()?;
    let log_path = log_tmp.path().to_path_buf();
    let (log_file, _) = log_tmp.keep()?;
    let log_stderr = log_file.try_clone()?;

    let mut cmd = crate::platform::shell_command_configured(&effective_command);
    crate::tools::invocation_context::apply_to_shell(&mut cmd)?;
    let mut child = cmd
        .current_dir(work_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log_file))
        .stderr(std::process::Stdio::from(log_stderr))
        .spawn()?;
    let job_pid = child.id();

    let ref_id = ctx.output_buffer.store_background(BackgroundJob {
        log_path: log_path.clone(),
        command: resolved_command.to_string(),
        state: JobState::Running,
        unfiltered_output: None,
    });

    // The completion record. Written BEFORE the supervisor is spawned, so the
    // supervisor's `finished` write can never be overtaken by this `running` write:
    // ordering by construction, not by a lock.
    let record_file = record_path(
        ctx.output_buffer.record_dir(),
        ctx.output_buffer.record_token(),
        &ref_id,
    );
    let mut record =
        JobRecord::running(&ref_id, resolved_command, job_pid).with_log_path(&log_path);
    let first_write = write_record(&record_file, &record);

    // The supervisor outlives this call deliberately: it is not tied to the tool
    // future, so cancelling the call does not discard the outcome. It holds an
    // `Arc<OutputBuffer>` clone, which is what makes the write-after-return legal.
    let buffer = ctx.output_buffer.clone();
    let supervised_id = ref_id.clone();
    let supervised_record = record_file.clone();
    let captured = capture.is_some();
    let original_command = resolved_command.to_string();
    // The key under which the usage recorder and this supervisor meet (`usage::job_ends`): the
    // record path the start result names. A start whose record was not written has none.
    let job_key = first_write
        .is_ok()
        .then(|| record_file.display().to_string());
    tokio::spawn(async move {
        let state = match child.wait().await {
            Ok(status) => JobState::Exited {
                code: status.code(),
            },
            Err(e) => JobState::Failed {
                error: e.to_string(),
            },
        };
        // `None` for a job killed by a signal or one that could not be waited on: no exit to record.
        let exit_code = match &state {
            JobState::Exited { code } => code.map(i64::from),
            _ => None,
        };
        // The producer's stream and status, read once the job has ended and named before the
        // record and the state, so a reader that sees the end sees them too. The guards drop at
        // the end of this task and remove the files.
        if let Some(file) = &producer_status {
            record.producer_exit_code = super::output::read_producer_status(file);
        }
        let unfiltered = capture
            .as_ref()
            .and_then(super::output::read_capture)
            .and_then(|read| {
                // Without `tee`'s own `end` the capture may be a prefix.
                let stopped = tee_stop.as_ref().is_some_and(super::output::read_tee_stop);
                super::output::store_capture(
                    read.text,
                    read.cut || stopped,
                    &original_command,
                    exit_code.map_or(-1, |c| c as i32),
                    &buffer,
                )
            });
        if let Some((handle, ..)) = unfiltered {
            buffer.set_job_unfiltered(&supervised_id, handle.clone());
            record.unfiltered_output = Some(handle);
        }
        // The record is written here, before `set_job_state` and never through it:
        // `set_job_state` silently does nothing once the handle has been evicted,
        // and an evicted live job is exactly the one whose waiter has no other channel.
        record.finish(&state);
        if let Err(e) = write_record(&supervised_record, &record) {
            tracing::warn!(
                "failed to write final record {}: {}",
                supervised_record.display(),
                e
            );
        }
        buffer.set_job_state(&supervised_id, state);
        // The job's exit goes to the usage row of the call that started it. After the state is
        // set, so the waiter's wake never waits for a database write.
        if let Some(key) = job_key {
            crate::usage::job_ends::job_ended(&key, exit_code);
        }
    });

    // No `exit_code` key: the job has just started and no status exists to
    // report. `format_run_command`'s three-state match reads that absence as
    // "running", which is correct here precisely because this response is
    // emitted at spawn time rather than five seconds later.

    // Only a caller the harness itself names as a subagent gets the subagent's text; an unnamed one
    // keeps the main agent's. Codex and agy name theirs in the call's own metadata.
    let native_subagent = crate::tools::invocation_context::current_subagent_client();
    let is_subagent = native_subagent.is_some()
        || crate::session_key::current_agent_caller().is_some_and(|caller| caller.is_subagent);
    let mut hint = if is_subagent {
        subagent_start_hint(
            &ref_id,
            // Windows: Git Bash's `kill` takes its own process ids, not this one.
            job_pid.filter(|_| cfg!(unix)),
            super::client_cut(native_subagent).map(|cut| cut.limit_secs),
        )
    } else {
        format!(
            "Started; outcome not yet observed. If the codescout-companion hook is active, end your \
             turn: a wake message arrives when the job ends. If the job runs past 120 minutes, a \
             \"still running\" wake ends that watcher: then run one run_command that names {} \
             (for example tail -1), or no end wake arrives. Without a wake, use your harness's \
             timer if available and read the job with run_command(\"tail -50 {}\") for its state. \
             To be woken at a time or on a condition, start `sleep 300` or `timeout 600 sh -c 'until \
             <test>; do sleep 5; done'` the same way (exit 124 means the time ran out); do not loop \
             inside a script.",
            ref_id, ref_id
        )
    };
    if captured {
        hint.push_str(
            " The log holds the filter's output; the producer's stream, up to where the filter \
             stopped, is named as `unfiltered_output` in the job's `jobs` entry and record once it \
             ends.",
        );
    }
    let mut response = serde_json::json!({ "output_id": ref_id });
    if let Some(why) = tee_skipped {
        response["unfiltered_output_skipped"] = serde_json::json!(why);
    }
    match first_write {
        Ok(()) => {
            response["record"] = serde_json::json!(record_file.display().to_string());
            hint.push_str(" You can also read `state` and `exit_code` in the `record` JSON.");
        }
        Err(e) => {
            tracing::warn!(
                "failed to write job record {}: {}",
                record_file.display(),
                e
            );
            response["record_error"] = serde_json::json!(e.to_string());
            hint.push_str(
                " No completion record could be written, so no wake-up will come for this job.",
            );
        }
    }
    response["hint"] = serde_json::json!(hint);
    Ok(response)
}

/// SF-4: is `path` safe to interpolate into a shell command?
///
/// The tee target is always generated by `tempfile` under the system temp dir,
/// never user input, so this is a tripwire against that assumption breaking —
/// not the primary defence (the path is also single-quoted at the call site).
///
/// Permitted beyond alphanumerics: `/` `-` `_` `.` plus two Windows-specific
/// characters that a `%TEMP%` path routinely contains and whose absence made
/// this check reject *every* Windows path:
/// - `:` — the drive-letter prefix (`C:/...`).
/// - `~` — 8.3 short names (`C:/Users/MAILIN~1.002/...`), which Windows uses
///   whenever the long name is over 8 chars or contains a dot. Bash performs
///   tilde expansion only at the *start* of a word; this path always begins
///   with a drive letter, so an interior `~` is literal.
///
/// Pure + cross-platform so its tests run on every CI target.
pub(super) fn tee_path_is_safe(path: &str) -> bool {
    !path.is_empty()
        && path.chars().all(|c| {
            c.is_alphanumeric()
                || c == '/'
                || c == '-'
                || c == '_'
                || c == '.'
                || c == ':'
                || c == '~'
        })
}

/// A temp file beside the capture (the producer's exit status, `tee`'s record), under the same rules as
/// the capture file (unpredictable name, forward-slash path, [`tee_path_is_safe`]), or `None` when it
/// cannot be made. Never a reason to refuse a command: without a status file the splice leaves the
/// producer unwrapped, and without a record a background run takes no capture.
fn side_file(tmp_dir: &std::path::Path, prefix: &str) -> Option<TmpfileGuard> {
    let path = tempfile::Builder::new()
        .prefix(prefix)
        .tempfile_in(tmp_dir)
        .ok()?
        .into_temp_path();
    let shell_path = crate::platform::shell_path_str(&path);
    path.keep().ok()?;
    // The guard owns the file from here, so an unsafe path drops it and removes it again.
    let guard = TmpfileGuard(shell_path);
    tee_path_is_safe(&guard.0).then_some(guard)
}

/// Writes [`TEE_RECORD_HEAD`](super::super::command_summary::TEE_RECORD_HEAD) into the record at
/// `path`. An error, such as a full disk, means that `tee` could not be stopped through this file.
pub(super) fn start_tee_record(path: &str) -> std::io::Result<()> {
    std::fs::write(path, super::super::command_summary::TEE_RECORD_HEAD)
}

/// What tee injection decided for one command.
pub(super) struct TeeInjection {
    /// The command to run: spliced with a `tee` capture, or the original untouched.
    pub(super) command: String,
    /// Deletes the capture file when dropped. `None` when nothing is being captured.
    pub(super) capture: Option<TmpfileGuard>,
    /// Why a capture that WOULD have been taken was skipped, for the caller to surface.
    /// `None` both when there was nothing to capture (no terminal filter) and when the
    /// capture is in place — only a capture that was wanted and could not be made sets it.
    pub(super) skipped: Option<String>,
    /// Everything after the spliced `|` (`B | C` in `A | tee cap | B | C`; just `B` for a single
    /// pipe), `None` when nothing is captured. `tee_splice_point` picks the pipe: the first one at
    /// nesting depth 0, so the capture is the producer's own stream, and only when the text after
    /// it is ONE pipeline whose last stage is a terminal filter. So this is the rest of that
    /// pipeline and nothing else: no `;` / `&&` tail and no heredoc body, and no fallback to
    /// another pipe when those fail (the command then runs untouched and this is `None`).
    /// Only the LAST stage is known to be a terminal filter, and the text before the pipe can set
    /// context the filter ran in, so being capturable does NOT make it safe to run again: the
    /// timeout path re-runs it over the partial capture only when
    /// `command_summary::filter_is_replayable(prefix, filter)` says so.
    pub(super) filter: Option<String>,
    /// The text before the spliced `|` (`A`), `Some` exactly when `filter` is: what
    /// `filter_is_replayable` judges the producer side by.
    pub(super) prefix: Option<String>,
    /// Deletes the file the producer's exit status was asked to be written to when dropped. `Some`
    /// only when the splice wrapped the producer in a group that records `$?` there
    /// (`SplicePlan::producer_start` was `Some` and the file could be made); read back with
    /// `output::read_producer_status` once the command has ended.
    pub(super) producer_status: Option<TmpfileGuard>,
    /// Deletes the record of `AfterFilter::StopTee` when dropped. The filter side stops `tee`
    /// through it on exit, and the `tee` stage appends `end` once `tee` has copied the whole
    /// stream. Read it back with `output::read_tee_stop`.
    pub(super) tee_stop: Option<TmpfileGuard>,
}

#[cfg(test)]
thread_local! {
    /// Test-only override of the directory the tee capture is created in. Per-THREAD, not
    /// process env: `set_var` is process-global and races every other test in the binary
    /// (`docs/conventions/test-env-isolation.md`). Sound only because `#[tokio::test]`
    /// runs on one thread and `inject_tee` executes inline on it, never on a spawned task.
    pub(super) static TEE_DIR_OVERRIDE: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

fn tee_dir() -> std::path::PathBuf {
    #[cfg(test)]
    {
        if let Some(dir) = TEE_DIR_OVERRIDE.with(|d| d.borrow().clone()) {
            return dir;
        }
    }
    std::env::temp_dir()
}

fn inject_tee(resolved_command: &str, buffer_only: bool) -> anyhow::Result<TeeInjection> {
    inject_tee_in(resolved_command, buffer_only, &tee_dir(), false)
}

/// GNU tail in follow mode observes a closed stdout pipe even when the file is quiet.
fn is_tail_follow(command: &str) -> bool {
    let words = crate::util::path_security::stage_command(command);
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    if program.rsplit('/').next() != Some("tail") {
        return false;
    }

    let mut follow = false;
    for arg in args.iter().take_while(|arg| arg.as_str() != "--") {
        match arg.as_str() {
            "--help" | "--version" => return false,
            "--follow" | "--follow=name" | "--follow=descriptor" => follow = true,
            _ => {
                if let Some(flags) = arg
                    .strip_prefix('-')
                    .filter(|flags| !flags.starts_with('-'))
                {
                    // -n, -c and -s take the rest of the bundle as their value.
                    follow |= flags
                        .chars()
                        .take_while(|flag| !matches!(flag, 'n' | 'c' | 's'))
                        .any(|flag| matches!(flag, 'f' | 'F'));
                }
            }
        }
    }
    follow
}

/// `inject_tee` with the capture directory as an argument, so a test can hand it one that
/// cannot be written to without touching process env.
///
/// **The capture is a best-effort side channel, and a failure to create it must not become
/// a refused command.** It exists only to offer the unfiltered stream as a bonus
/// `@cmd_*` buffer; the command it instruments does not need it. Creating the file used to
/// propagate its error with `?`, so a full `/tmp` refused every filter-terminated command
/// — on a machine with native `Bash` denied, that is no working shell at the moment one is
/// needed to diagnose the full disk. Now the command runs un-teed and `skipped` says why.
/// The `tee_path_is_safe` tripwire below is a different kind of failure — a path the shell
/// must not be handed — and stays a refusal.
/// docs/issues/archive/2026-09-24-run-command-refuses-a-filtered-command-when-tmp-is-full.md
///
/// Background jobs, Linux `tail` in follow mode and a filter behind `timeout` stop `tee` when the
/// filter exits.
/// Other foreground pipelines drain up to the capture limit.
pub(super) fn inject_tee_in(
    resolved_command: &str,
    buffer_only: bool,
    tmp_dir: &std::path::Path,
    background: bool,
) -> anyhow::Result<TeeInjection> {
    use super::super::command_summary::{
        filter_has_a_time_limit, plan_tee_splice, AfterFilter, ProducerStatus,
    };
    let untouched = |skipped: Option<String>| TeeInjection {
        command: resolved_command.to_string(),
        capture: None,
        skipped,
        filter: None,
        prefix: None,
        producer_status: None,
        tee_stop: None,
    };
    if buffer_only {
        return Ok(untouched(None));
    }
    // `tee_splice_point` scans a heredoc-masked copy: a `|` inside a heredoc BODY is data
    // destined for a file, not pipeline syntax, and the splice used to land in written content. See
    // docs/issues/archive/2026-08-19-run-command-rewrites-pipes-inside-heredoc-content.md.
    let Some(plan) = plan_tee_splice(resolved_command) else {
        return Ok(untouched(None));
    };
    let pipe_pos = plan.pipe_pos;
    let skip = |why: &dyn std::fmt::Display| {
        untouched(Some(format!(
            "the unfiltered-output capture was skipped: its temp file could not be created in \
             {} ({why}). The command ran normally; only the `unfiltered_output` buffer is missing.",
            tmp_dir.display(),
        )))
    };
    // A follow-mode tail needs the same close-on-filter-exit behavior as a background job, and so
    // does a filter that the caller limited in time: the drain would run a slow producer past it.
    let stop_after_filter = background
        || filter_has_a_time_limit(&resolved_command[pipe_pos + 1..])
        || (cfg!(target_os = "linux")
            && plan
                .producer_start
                .is_some_and(|start| is_tail_follow(&resolved_command[start..pipe_pos])));
    // Without a record, run the plain pipeline instead of keeping a quiet producer open.
    let tee_stop = if stop_after_filter {
        match side_file(tmp_dir, "codescout-tee-pid-")
            .filter(|file| start_tee_record(&file.0).is_ok())
        {
            Some(file) => Some(file),
            None => {
                return Ok(skip(
                    &"the file that `tee` is stopped through could not be written",
                ))
            }
        }
    } else {
        None
    };
    // Use tempfile::NamedTempFile for unpredictable path (SF-3).
    // persist() converts it to a regular file we manage via TmpfileGuard.
    let named = match tempfile::Builder::new()
        .prefix("codescout-unfiltered-")
        .tempfile_in(tmp_dir)
    {
        Ok(named) => named,
        Err(e) => return Ok(skip(&e)),
    };
    let tmppath = named.into_temp_path();
    // Forward-slash form — this string is interpolated into a shell command
    // run by Git Bash on Windows, where `\` is an escape character. Rust's
    // fs APIs accept the forward-slash form too, so TmpfileGuard cleanup is
    // unaffected.
    let tmpfile = crate::platform::shell_path_str(&tmppath);
    // Keep the file on disk — TmpfileGuard handles cleanup.
    if let Err(e) = tmppath.keep() {
        return Ok(skip(&e));
    }
    // Safety (SF-4): see tee_path_is_safe. The path is also single-quoted
    // below, so this is a tripwire rather than the only defence.
    if !tee_path_is_safe(&tmpfile) {
        return Err(RecoverableError::new(format!(
            "temporary file path contains unexpected characters: {}",
            tmpfile,
        ))
        .into());
    }
    // Single-quote the path: commands run under a POSIX shell on both
    // platforms now, and quoting neutralises anything the allowlist might
    // not anticipate (a future temp-dir naming scheme, a space in the path).
    // `'` itself is excluded by the allowlist, so the quoting cannot be
    // escaped from.
    // The tee goes at the splice point (`tee_splice_point`: the first pipe at nesting depth 0, only
    // when the rest is one pipeline ending in a terminal filter and the shell parses both the
    // command and the spliced text), so in a chain
    // (`cargo test | grep x | head -20`) the capture is the producer's own stream and the
    // whole chain runs inside the group. A command that does not qualify never reaches here:
    // it runs untouched, with no capture and no fallback to another pipe.
    // The filter side is wrapped in a group that, once the filter exits, drains up to the
    // capture store limit of what it left unread and then exits with the FILTER's status.
    // Without the drain an early-exit filter (`head -N`) closes the pipe, `tee` takes SIGPIPE,
    // and the capture is cut to what arrived before that — which the response then reported
    // as the whole stream. The drain is bounded because the handle keeps no more than that
    // limit anyway. A FAST endless producer (`yes | head -1`) still ends at once: the group
    // exits after the bound, the pipe closes and the producer stops. A SLOW one (fewer bytes
    // than the bound before `timeout_secs`) never reaches the bound, so it runs to the
    // timeout, where the result is flagged `capture_incomplete`: the filter run once over the
    // partial capture when `filter_is_replayable` allows it, else the capture's handle with
    // `filter_not_run`. Pinned by `a_slow_endless_producer_into_head_runs_to_the_timeout`.
    // POSIX only: `sh -c` may be dash. The shape (`splice_tee`) puts the newline before `s=$?` (not
    // `;`) so a trailing `# comment` in the filter cannot swallow the closing brace. The group
    // sits on the filter's side of the pipe, so the producer's stderr is not piped into it.
    // The `tee` runs under `ulimit -f` (`splice_tee`), so the capture FILE is bounded for every
    // filter, a whole-stream one (`grep`, `tail`) included, while the filter still reads it all.
    let filter = resolved_command[pipe_pos + 1..].trim_start().to_string();
    let prefix = resolved_command[..pipe_pos].to_string();
    // The status file is a bonus like the capture: a producer that cannot be wrapped, or a file
    // that cannot be made, leaves the producer as written and the response without
    // `producer_exit_code`. It never refuses the command and never skips the capture.
    let producer_status = plan
        .producer_start
        .and_then(|start| Some((start, side_file(tmp_dir, "codescout-producer-status-")?)));
    let command = super::super::command_summary::splice_tee(
        resolved_command,
        pipe_pos,
        &tmpfile,
        super::output::CAPTURE_STORE_LIMIT_BYTES,
        match &tee_stop {
            Some(file) => AfterFilter::StopTee(&file.0),
            None => AfterFilter::Drain(super::output::CAPTURE_STORE_LIMIT_BYTES),
        },
        producer_status
            .as_ref()
            .map(|(start, file)| ProducerStatus {
                start: *start,
                path: &file.0,
            }),
    );
    Ok(TeeInjection {
        command,
        capture: Some(TmpfileGuard(tmpfile)),
        skipped: None,
        filter: Some(filter),
        prefix: Some(prefix),
        producer_status: producer_status.map(|(_, file)| file),
        tee_stop,
    })
}

/// Seconds the filter of a timed-out command gets to run once over the partial capture.
pub(super) const TIMEOUT_FILTER_GRACE_SECS: u64 = 5;

/// Run `filter` once through the platform shell with the capture file at `capture_path` as its
/// stdin. The timeout path calls this after it stopped the producer (`SIGTERM`: the group may live
/// up to `KILL_GRACE` more), and only for a filter
/// `command_summary::filter_is_replayable` passed, so a timed-out filtered command returns what its
/// filter makes of the partial capture.
///
/// Every outcome is distinct ([`FilterRun`]): the filter's stdout, stderr and exit code when it
/// ended within `grace`; `GraceExpired` when it did not; `NotRun` with the reason when it could not
/// be started. The filter's whole process group is killed whenever the wait does not complete:
/// on expiry, and when the future is dropped during the grace (the call was cancelled). That is
/// the foreground spawn's [`PgidKillGuard`] on Unix and its kill-on-close job on Windows;
/// `kill_on_drop` alone ends only the shell and leaves the filter's stages running.
pub(super) async fn run_filter_on_capture(
    filter: &str,
    capture_path: &str,
    work_dir: &Path,
    grace: std::time::Duration,
) -> FilterRun {
    let stdin = match std::fs::File::open(capture_path) {
        Ok(file) => file,
        Err(e) => {
            tracing::warn!(path = %capture_path, error = %e, "tee capture unreadable for the filter");
            return FilterRun::NotRun("the capture file could not be opened for the filter".into());
        }
    };
    let mut cmd = crate::platform::shell_command_configured(filter);
    if let Err(e) = crate::tools::invocation_context::apply_to_shell(&mut cmd) {
        tracing::warn!(error = %e, "the filter of a timed-out command could not be configured");
        return FilterRun::NotRun("the filter's shell could not be configured".into());
    }
    cmd.current_dir(work_dir)
        .stdin(std::process::Stdio::from(stdin))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            tracing::warn!(error = %e, "the filter of a timed-out command could not be started");
            return FilterRun::NotRun("the filter could not be started".into());
        }
    };
    // `process_group(0)` in the platform builder: the group id is the shell's pid. Armed until the
    // wait completes, so a drop of this future at any await below kills the group.
    #[cfg(unix)]
    let mut guard = PgidKillGuard(child.id().map(|id| id as i32), KILL_GRACE);
    // Dropped with this future, which closes the job and ends the filter's tree.
    #[cfg(windows)]
    let _job_guard = crate::platform::kill_on_close_job(&child);
    match tokio::time::timeout(grace, child.wait_with_output()).await {
        Ok(Ok(output)) => {
            // Waited to completion: the group may be gone and its id reused, so do not kill it.
            #[cfg(unix)]
            {
                guard.0 = None;
            }
            FilterRun::Ran {
                stdout: String::from_utf8_lossy_owned(output.stdout),
                stderr: String::from_utf8_lossy_owned(output.stderr),
                exit_code: output.status.code().unwrap_or(-1),
            }
        }
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "the filter of a timed-out command failed");
            FilterRun::NotRun("waiting on the filter failed".into())
        }
        // The guard, still armed, kills the group as this returns.
        Err(_) => FilterRun::GraceExpired,
    }
}

/// What running a timed-out command's filter over its partial capture produced.
#[derive(Debug, PartialEq)]
pub(super) enum FilterRun {
    /// The filter ended within its grace. Raw text: the caller scrubs it.
    Ran {
        stdout: String,
        stderr: String,
        exit_code: i32,
    },
    /// The filter was still running when its grace expired, and was killed.
    GraceExpired,
    /// Nothing ran, or nothing usable came back, for this reason (`filter_not_run`).
    NotRun(String),
}

/// Classify a command into a known-slow bucket. Returns a short label used
/// to tailor the timeout-error hint. Conservative — only matches strong
/// signals (test runners, build systems, ETL/training pipelines) so the
/// generic fallback hint still fires for ad-hoc commands.
///
/// Source for the patterns: docs/usage-reports/2026-05-27-usage-analysis.md
/// query F (slow run_commands) — the top-15 timeout offenders.
pub(crate) fn classify_slow_command(cmd: &str) -> Option<&'static str> {
    let lower = cmd.to_lowercase();
    if lower.contains("pytest")
        || lower.contains("cargo test")
        || lower.contains("npm test")
        || lower.contains("pnpm test")
        || lower.contains("yarn test")
        || lower.contains("tox ")
    {
        return Some("test suite");
    }
    if lower.contains("cargo build")
        || lower.contains("npm run build")
        || lower.contains("pnpm build")
        || lower.contains("yarn build")
        || lower.contains("make ")
        || lower.contains("gradle ")
        || lower.contains("./gradlew")
        || lower.contains("mvn ")
        || lower.contains("./scripts/build")
        || lower.contains("docker build")
    {
        return Some("build");
    }
    if lower.contains(" ingest")
        || lower.contains(" eval")
        || lower.contains("benchmark")
        || lower.contains(" training")
        || lower.contains(" train ")
    {
        return Some("ETL/eval/training");
    }
    if lower.contains("uv run python")
        || lower.contains("python -m ")
        || lower.contains("python scripts/")
        || lower.contains("codescout py ")
    {
        return Some("python script");
    }
    None
}

/// What `RunCommand::call` knows about one call that the response must carry. Handed to
/// `run_command_inner` so the inline-or-summary gate measures it with the response it joins.
#[derive(Default)]
pub(crate) struct CallNotes {
    /// Said when `call` corrected the timeout parameter (`timeout_hint`).
    pub timeout_hint: Option<String>,
    /// `↻ <handle> refreshed from disk` lines for the `@file_*` handles `resolve_refs` re-read,
    /// prepended to `stdout` where the response has one.
    pub stdout_prefix: String,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_command_inner(
    original_command: &str,
    resolved_command: &str,
    timeout_secs: u64,
    acknowledge_risk: bool,
    cwd_param: Option<&str>,
    buffer_only: bool,
    run_in_background: bool,
    root: &Path,
    security: &crate::util::path_security::PathSecurityConfig,
    ctx: &ToolContext,
    // What `call` knows about this call that the response must carry. Measured by the
    // inline-or-summary gate below (`LateKeys`), not added after it.
    notes: &CallNotes,
) -> anyhow::Result<Value> {
    use crate::util::path_security::{is_dangerous_command, GuardMode};

    // --- Step 1.5: Half-made worktree gate ---
    // Before the dangerous-command gate: its `@ack_*` handle replays with `acknowledge_risk`, so a
    // `git reset --hard` there would reach the main checkout with this reason never shown. A `cwd`
    // that does not resolve gets its own refusal at step 4.
    if !buffer_only && !acknowledge_risk {
        check_half_made_worktree(resolved_command, root, cwd_param, false)?;
    }

    // --- Step 2: Dangerous command gate ---
    // Order: (a) acknowledge_risk bypass → (b) pending_ack two-round-trip fallback.
    if !buffer_only && !acknowledge_risk {
        // Use resolved_command (with @refs substituted) so buffer-only grep/awk
        // commands don't get flagged for patterns in the buffer content.
        if let Some(reason) = is_dangerous_command(resolved_command, security) {
            let handle = ctx.output_buffer.store_dangerous(
                resolved_command.to_string(),
                cwd_param.map(str::to_string),
                timeout_secs,
                run_in_background,
            );
            return Ok(serde_json::json!({
                "pending_ack": handle,
                "reason": reason,
                "hint": format!("run_command(\"{handle}\") to execute")
            }));
        }
    }

    // --- Step 2.5: Source file access block ---
    // `Permissive` skips it, like the built-in dangerous patterns at step 2.
    if !buffer_only && !acknowledge_risk && security.guard_mode == GuardMode::Strict {
        if let Some(hint) =
            crate::util::path_security::check_source_file_access(resolved_command, root)
        {
            return Err(RecoverableError::with_hint(
                "shell access to source files is blocked",
                &hint,
            )
            .into());
        }
    }

    // --- Step 2.6: Commit-message backtick gate ---
    // Sits WITH the other policy gates rather than ahead of them: a command blocked for
    // any other reason is blocked whatever its message contains, and answering "backtick"
    // first would change what every other refusal reads as. Same ordering rule the shell
    // preflight at step 4.3 had to learn across two CI rounds.
    if !buffer_only && !acknowledge_risk {
        if let Some(inner) =
            crate::util::path_security::commit_message_backtick_hazard(resolved_command)
        {
            return Err(RecoverableError::with_hint(
                format!(
                    "the commit message contains a backtick the shell evaluates before git \
                     runs: `{inner}` executes as a command and its output replaces that text"
                ),
                "Write the message with a quoted heredoc and `git commit -F` — what 97% of \
                 this repo's backtick-bearing commits already do:\n  \
                 cat > /tmp/msg <<'EOF'\n  <message>\n  EOF\n  git commit -F /tmp/msg\n\
                 Otherwise escape each backtick as \\`, or drop the backticks. Pass \
                 acknowledge_risk=true if the substitution is genuinely intended.",
            )
            .into());
        }
    }

    // --- Step 2.6b: Door shell-expansion gate ---
    // A `codescout call` / `codescout box` text field, and the `--body` of `codescout doc
    // create|update`, is markdown, and markdown carries
    // backticks and `$`. In an unquoted heredoc or a double-quoted JSON argument or --body the shell
    // expands them before codescout reads the text, with no report. Same placement and
    // same condition as step 2.6, for the same reason. (Numbered 2.6b because step 2.7
    // below is the pgrep wait-loop gate.)
    if !buffer_only && !acknowledge_risk {
        if let Some((hazard, live)) =
            crate::util::path_security::door_shell_refusal(resolved_command)
        {
            use crate::util::path_security::DoorShellHazard;
            let invoked = crate::util::path_security::door_invocations(resolved_command);
            let doc_only = invoked.doc_verb && !invoked.call_or_box;
            let error = match hazard {
                DoorShellHazard::UnquotedHeredoc { delimiter } => format!(
                    "the heredoc `<<{delimiter}` is unquoted, so the shell runs backticks and \
                     expands `$` in its body before codescout reads it"
                ),
                DoorShellHazard::DoubleQuotedJson { excerpt } => format!(
                    "the JSON argument is in double quotes, so the shell runs backticks and \
                     expands `$` in it before codescout reads it: {excerpt}"
                ),
                DoorShellHazard::DoubleQuotedBody { excerpt } => format!(
                    "the --body text is in double quotes, so the shell runs backticks and \
                     expands `$` in it before codescout reads it: {excerpt}"
                ),
            };
            let call_hint = "Put the body after the command with a quoted delimiter, and keep the JSON in \
                 single quotes:\n  \
                 codescout call doc '{\"action\":\"create\",\"kind\":\"…\",\"title\":\"…\",\"rel_path\":\"docs/…\"}' --text body - <<'EOF'\n  \
                 <markdown>\n  EOF\n\
                 An update that overwrites a whole body:\n  \
                 codescout call doc '{\"action\":\"update\",\"id\":\"…\",\"patch\":{}}' --text /patch/body - <<'EOF'\n";
            let doc_hint =
                "Pass the body on stdin with --body - and a quoted delimiter (or put a literal \
                 body in single quotes):\n  \
                 codescout doc update <id> --body - <<'EOF'\n  \
                 <markdown>\n  EOF\n  \
                 codescout doc create --kind … --title … --rel-path docs/… --body - <<'EOF'\n";
            // A `codescout box` call teaches the `box` form: another door's examples cost a turn.
            let box_hint = "Keep the JSON in single quotes, and put a long body after it on stdin with a \
                 quoted delimiter:\n  \
                 codescout box <key> edit <entry> '{\"fields\":{\"name\":\"value\"}}'\n  \
                 codescout box <key> add '{\"title\":\"…\",\"kind\":\"…\"}' --text body - <<'EOF'\n  \
                 <markdown>\n  EOF\n";
            let box_only = invoked.box_verb && !invoked.call_verb && !invoked.doc_verb;
            let hint = if doc_only {
                format!("{doc_hint}Pass acknowledge_risk=true if the expansion is intended.")
            } else if box_only {
                format!("{box_hint}Pass acknowledge_risk=true if the expansion is intended.")
            } else if invoked.doc_verb {
                format!(
                    "{call_hint}{doc_hint}Pass acknowledge_risk=true if the expansion is intended."
                )
            } else {
                format!("{call_hint}Pass acknowledge_risk=true if the expansion is intended.")
            };
            let hint = format!(
                "{hint} To expand on purpose, set every value at the start of the command \
                 (`V=$(…)`), before the first heredoc, JSON or --body, and use only `$V` after \
                 it; move other commands to their own call. Found: {live}"
            );
            return Err(RecoverableError::with_hint(error, hint).into());
        }
    }

    // --- Step 2.7: Self-matching `pgrep -f` wait loop ---
    // The loop can never end: `pgrep -f` finds the shell that carries its own pattern.
    // A policy gate like 2.6, so it sits after the ones that refuse on a command's content.
    // FR-14, docs/trackers/frictions/run-command-wait-loops-are-two-thirds-of-the-slowest-calls.md
    if !buffer_only && !acknowledge_risk {
        if let Some(clause) = crate::util::path_security::self_matching_pgrep_loop(resolved_command)
        {
            return Err(RecoverableError::with_hint(
                format!(
                    "`{clause}` inside a wait loop never ends: `pgrep -f` matches the whole \
                     command line, and that includes the shell that runs this loop"
                ),
                "Wait on the process id instead: run_command(\"tail --pid=<pid> -f /dev/null\", \
                 run_in_background=true) ends when that process ends and wakes you. To find the \
                 pid by name, write one character of the pattern as a bracket class, for \
                 example pgrep -f \"[e]val_run\": the class does not match its own text. For \
                 work this call can start, use run_in_background=true and end the turn. A \
                 subagent gets no wake: give it a foreground timeout_secs. Pass \
                 acknowledge_risk=true if the loop is intended.",
            )
            .into());
        }
    }

    // --- Step 3: Shell command mode check (skip for buffer-only queries) ---
    if !buffer_only {
        check_shell_command_mode(security)?;
    }

    // --- Step 4: Resolve working directory ---
    let work_dir = resolve_work_dir(root, cwd_param)?;

    // --- Step 4.2: Incompatible-parameter gate ---
    // Hoisted above the preflight with the other policy checks: this rejection is
    // about the caller's arguments and is true on any host, shell or no shell.
    if run_in_background && buffer_only {
        return Err(RecoverableError::with_hint(
            "run_in_background cannot be used with buffer queries",
            "Remove run_in_background, or run the query as a plain command without @ref interpolation.",
        )
        .into());
    }

    // --- Step 4.3: Shell preflight ---
    // LAST check before anything is spawned, and that ordering is the contract:
    // every gate above rejects on policy or arguments and is true whether or not
    // a shell exists, so answering "no shell" first would replace the real reason
    // for the refusal with an environmental one. On Windows every spawn goes
    // through Git Bash; without one the OS answers `program not found`, which
    // names neither the requirement nor the fix.
    // See docs/issues/archive/2026-08-08-run-command-unusable-without-git-bash.md (WIN-36).
    if let Some(hint) = crate::platform::shell_unavailable_hint() {
        return Err(
            RecoverableError::with_hint("no POSIX shell available to run commands", hint).into(),
        );
    }

    // --- Step 4.7: Background spawn, returning at spawn time ---
    if run_in_background {
        return spawn_background_command(resolved_command, &work_dir, ctx).await;
    }

    // --- Step 4.5: Tee injection for terminal filter commands ---
    // When the last pipe stage is a known filter (grep, head, tail, sed, awk, etc.),
    // inject `tee /tmp/codescout-unfiltered-XXXX` before the filter so the caller
    // can surface the unfiltered stream as a buffer ref without re-running the command.
    let TeeInjection {
        command: effective_command,
        capture: unfiltered_tmpfile,
        skipped: tee_skipped,
        filter: tee_filter,
        prefix: tee_prefix,
        producer_status,
        tee_stop,
    } = inject_tee(resolved_command, buffer_only)?;

    // --- Step 5: Execute command ---
    // On Unix we spawn into a new process group (process_group(0) → PGID = child PID)
    // so killpg() can reap the entire tree on timeout.  Without this, dropping the tokio
    // future orphans curl/grep/tee/head and they keep running until the download finishes.
    //
    // The `PgidKillGuard` is the cancellation lifeline: when the rmcp request is cancelled (user
    // pressed Escape), call_tool_inner drops the tool future, which drops `child_output_fut`
    // and the guard with it, and the guard stops the whole group: `SIGTERM`, then `SIGKILL` after
    // `kill_grace`. The timeout arm below sends nothing of its own. The foreground child is NOT spawned
    // with `kill_on_drop(true)`: tokio would SIGKILL the leader first, and an immediate SIGKILL
    // leaves a killed git's lock files (`.git/index.lock`) behind.
    //
    // We also reset SIGPIPE to SIG_DFL in pre_exec.  Claude Code's Node.js parent sets
    // SIGPIPE=SIG_IGN; every spawned process inherits it, so with SIG_IGN a pipeline whose
    // reader exits early (`yes | head -1`) would never end: the writer gets EPIPE it ignores
    // and keeps going.  The reset keeps that ending for pipelines we do not splice.  For a
    // spliced `| tee cap | { filter; drain; }` the bounded drain, not SIGPIPE, decides how far
    // the producer runs: the group reads up to the capture store limit after the filter exits,
    // so a finite stream within it is captured whole. A fast endless one ends when that bound
    // is read and the pipe closes; a slow one runs to the timeout (see `inject_tee_in`).
    #[cfg(unix)]
    let child_output_fut = {
        // Base config (sh -c, GIT_PAGER, process_group(0), SIGPIPE reset,
        // stdin=null) comes from the shared platform builder; foreground only
        // adds piped stdio (and no kill_on_drop, see below).
        let mut cmd = crate::platform::shell_command_configured(&effective_command);
        crate::tools::invocation_context::apply_to_shell(&mut cmd)?;
        cmd.current_dir(&work_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            // NOT `kill_on_drop(true)`: tokio would SIGKILL the leader at once, before the guard's
            // SIGTERM. For `sh -c "git commit ..."` the leader IS git (the shell execs its last
            // command), and a git that dies by SIGKILL leaves `.git/index.lock` behind (measured).
            // The guard below stops the whole group, leader included, SIGTERM first.
            .kill_on_drop(false);
        let child = cmd.spawn()?;
        let pgid: Option<i32> = child.id().map(|id| id as i32);
        // Drop guard: if the future is cancelled, we want the *entire pipeline* stopped — leader
        // and all — not just the shell. Armed here, at spawn, not on the future's first poll, so a
        // future dropped before it ever ran still stops the group it started.
        let guard = PgidKillGuard(pgid, kill_grace(resolved_command));
        let fut: std::pin::Pin<
            Box<dyn std::future::Future<Output = std::io::Result<std::process::Output>> + Send>,
        > = Box::pin(async move {
            let mut guard = guard;
            let result = child.wait_with_output().await;
            // Completion: disarm, so the Drop impl sees None and sends no signal. Not on `Err`:
            // a failed wait has not shown the group gone, and the child is no longer killed on
            // drop, so the guard must still stop it.
            if result.is_ok() {
                guard.0 = None;
            }
            result
        });
        fut
    };

    #[cfg(windows)]
    let child_output_fut = {
        // Capture stdout/stderr via temp files instead of pipes, and wait on the
        // *process* rather than on pipe EOF.
        //
        // On Windows a grandchild — git's helper exe, a Python subprocess, or an
        // EDR/AV DLL injected into the child — inherits the write end of a
        // captured pipe and can hold it open after our direct child has exited.
        // `.output()` waits for pipe EOF, so it never returns even though the
        // command finished. (The timeout hint below — "output() never gets EOF" —
        // is exactly this failure.) Redirecting to files and waiting on the
        // process means a lingering grandchild keeping a file handle open does
        // not block our read.
        //
        // The Git Bash `-c` invocation, MSYS arg-conversion opt-outs, GIT_PAGER,
        // and stdin=NUL all come from the shared platform builder
        // (`platform::shell_command_configured`). Foreground only adds the
        // file-capture stdio + kill_on_drop.
        let out_tmp = tempfile::Builder::new()
            .prefix("codescout-cmd-out-")
            .tempfile()?;
        let err_tmp = tempfile::Builder::new()
            .prefix("codescout-cmd-err-")
            .tempfile()?;
        let (out_file, out_path) = out_tmp.keep()?;
        let (err_file, err_path) = err_tmp.keep()?;
        // Establish cleanup guards BEFORE spawn so an early `?` (spawn failure)
        // still deletes the just-`keep()`d temp files. They are moved into the
        // future below, where they also drop on normal completion and on
        // future-drop (timeout / cancellation).
        let out_guard = TmpfileGuard(out_path.to_string_lossy().into_owned());
        let err_guard = TmpfileGuard(err_path.to_string_lossy().into_owned());

        let mut cmd = crate::platform::shell_command_configured(&effective_command);
        crate::tools::invocation_context::apply_to_shell(&mut cmd)?;
        cmd.current_dir(&work_dir)
            .stdout(std::process::Stdio::from(out_file))
            .stderr(std::process::Stdio::from(err_file))
            .kill_on_drop(true); // kills the shell itself on cancel/timeout (future drop)
        let mut child = cmd.spawn()?;

        // `kill_on_drop` terminates only the shell. Its own children survive —
        // with `bash -c "sleep 5 && touch x"` cancelling killed bash while sleep
        // ran to completion and touch still fired. A kill-on-close Job Object is
        // the Windows analogue of the Unix process-group kill used above: the
        // whole tree dies when this guard drops. Best-effort — `None` when the
        // job cannot be created, which just restores the old behaviour.
        let job_guard = crate::platform::kill_on_close_job(&child);

        let fut: std::pin::Pin<
            Box<dyn std::future::Future<Output = std::io::Result<std::process::Output>> + Send>,
        > = Box::pin(async move {
            // Guards (created before spawn) move in here; they drop on normal
            // completion *and* on future-drop (timeout / cancellation).
            let _out_guard = out_guard;
            let _err_guard = err_guard;
            let _job_guard = job_guard;
            let status = child.wait().await?;
            let stdout = std::fs::read(&out_path).unwrap_or_default();
            let stderr = std::fs::read(&err_path).unwrap_or_default();
            Ok(std::process::Output {
                status,
                stdout,
                stderr,
            })
        });
        fut
    };

    // Heartbeat: send the elapsed seconds as MCP progress every 3s while the command runs. It must
    // be `notifications/progress` and not a log text: Claude Code aborts a call that sends no
    // progress for 1800 s, and a log text does not count (measured 2026-12-30 on 2.1.358, with the
    // limit set to 20 s by `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT`).
    // AbortOnDrop guarantees the task is cancelled even when early `return`s fire.
    let progress_clone = ctx.progress.clone();
    let _heartbeat = AbortOnDrop(tokio::spawn(async move {
        let start = std::time::Instant::now();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            if let Some(p) = &progress_clone {
                p.report(start.elapsed().as_secs() as u32, None).await;
            }
        }
    }));

    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(timeout_secs),
        child_output_fut,
    )
    .await;
    let tee_stopped = tee_stop.as_ref().is_some_and(super::output::read_tee_stop);
    match outcome {
        Ok(Ok(output)) => {
            // Bug bc0cb248b224d1dd: scrub at the ONE point the raw streams become text, so the inline
            // response, the @cmd buffer, test compaction and a background job's `cat @bg_*` all see only
            // the scrubbed text. The tee capture is read from a file elsewhere and is scrubbed there.
            let stdout_text = String::from_utf8_lossy(&output.stdout);
            let stderr_text = String::from_utf8_lossy(&output.stderr);
            let stdout = redact_credentials(&stdout_text);
            let stderr = redact_credentials(&stderr_text);
            let redacted = stdout.count + stderr.count;
            // Read here, after the child exited: the wrapper wrote it when the producer ended.
            let producer_exit_code = producer_status
                .as_ref()
                .and_then(super::output::read_producer_status);
            let result = handle_successful_output_with(
                original_command,
                stdout.text.into_owned(),
                stderr.text.into_owned(),
                output.status.code().unwrap_or(-1),
                buffer_only,
                unfiltered_tmpfile,
                &work_dir,
                ctx,
                // Passed IN, not added afterwards: the summary-or-inline gate measures the response
                // including them. `unfiltered_output_skipped` says a wanted capture could not be
                // made; absent, the response would be indistinguishable from a command that simply
                // had no filter to capture.
                LateKeys {
                    redacted,
                    tee_skipped,
                    tee_stopped,
                    // Built here, after the child exited, so `jobs` reports what the read saw.
                    envelope: super::envelope_keys(
                        ctx,
                        original_command,
                        notes.timeout_hint.as_deref(),
                    ),
                    stdout_prefix: notes.stdout_prefix.clone(),
                    producer_exit_code,
                    terminated_by_signal: super::output::terminating_signal(&output.status),
                },
                // The shipped path reads the attribution knobs from the process environment.
                None,
            )
            .await?;
            Ok(result)
        }
        Ok(Err(e)) => Err(RecoverableError::new(format!("command execution error: {}", e)).into()),
        Err(_) => {
            // The group is already being stopped. `.await` consumed the `Timeout`, so the future
            // that held the child, and the `PgidKillGuard` inside it, was dropped when the await
            // completed, before this arm runs; the guard sent `SIGTERM` (then `SIGKILL` after
            // `kill_grace`) to the whole group. On Windows the job object ends the tree. Nothing
            // is sent from here.
            let hint = timeout_hint(
                original_command,
                timeout_secs,
                ctx.client_name().as_deref(),
                buffer_only,
            );
            let hint = if adds_a_worktree(original_command) {
                format!(
                    "{hint} A `git worktree add` that was cut can leave a half-made folder, and the \
                     branch of its `-b`. Before you repeat it, run `git worktree list`: delete the \
                     folder only if it is not listed, and name a branch that exists without `-b`."
                )
            } else {
                hint
            };
            let mut response = json!({
                "timed_out": true,
                "stderr": format!("Command timed out after {} seconds", timeout_secs),
                "exit_code": null,
                "hint": hint,
            });
            // A filtered command's producer was killed with its capture on disk: run the filter
            // once over that partial capture, within a grace of its own, and return what it makes
            // of it, flagged `capture_incomplete` — but only a filter whose replay is provably
            // pure (`filter_is_replayable`); any other gets `filter_not_run` and the handle. No
            // filter, an unreadable capture or an empty one: the bare shape above, as before.
            if let (Some(filter), Some(prefix), Some(capture)) = (
                tee_filter.as_deref(),
                tee_prefix.as_deref(),
                &unfiltered_tmpfile,
            ) {
                if let Some(super::output::CaptureRead {
                    text: content,
                    redacted: capture_redacted,
                    cut: capture_cut,
                }) = super::output::read_capture(capture)
                {
                    if !content.is_empty() {
                        let (run, filter_redacted) =
                            match super::super::command_summary::filter_is_replayable(
                                prefix, filter,
                            ) {
                                // The filter reads the file as it is on disk; its streams are scrubbed
                                // here, the stored capture by `read_capture` above.
                                Ok(()) => match run_filter_on_capture(
                                    filter,
                                    &capture.0,
                                    &work_dir,
                                    std::time::Duration::from_secs(TIMEOUT_FILTER_GRACE_SECS),
                                )
                                .await
                                {
                                    FilterRun::Ran {
                                        stdout,
                                        stderr,
                                        exit_code,
                                    } => {
                                        let stdout = redact_credentials(&stdout);
                                        let stderr = redact_credentials(&stderr);
                                        let count = stdout.count + stderr.count;
                                        (
                                            FilterRun::Ran {
                                                stdout: stdout.text.into_owned(),
                                                stderr: stderr.text.into_owned(),
                                                exit_code,
                                            },
                                            count,
                                        )
                                    }
                                    other => (other, 0),
                                },
                                Err(reason) => (FilterRun::NotRun(reason), 0),
                            };
                        let unfiltered = super::output::store_capture(
                            content,
                            capture_cut || tee_stopped,
                            original_command,
                            -1,
                            &ctx.output_buffer,
                        );
                        // The envelope keys go on BEFORE the stdout room is measured, as the
                        // normal path's gate measures them; `call` then leaves them as they are.
                        if unfiltered.is_some() {
                            if let Some(obj) = response.as_object_mut() {
                                obj.extend(super::envelope_keys(
                                    ctx,
                                    original_command,
                                    notes.timeout_hint.as_deref(),
                                ));
                            }
                        }
                        super::output::attach_partial_capture(
                            &mut response,
                            run,
                            unfiltered,
                            capture_redacted + filter_redacted,
                            original_command,
                        );
                    }
                }
            }
            Ok(response)
        }
    }
}
