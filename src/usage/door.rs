//! The door's row in `usage.db`.
//!
//! `codescout call doc` (`src/cli/call.rs`) runs a tool without the MCP server, so the
//! server's recorder ([`super::UsageRecorder`]) never sees it. This module writes the
//! one row such a call leaves, under the tool name `call:doc`, so a query over
//! `tool_calls` can tell a door call from an MCP `doc` call (`call:` is a prefix no MCP
//! tool carries).
//!
//! Two rules shape it:
//!
//! * It never creates the database. A project with no `usage.db` has not been served
//!   by codescout, and a script's call must not leave a `.codescout/` behind in it.
//! * A failure to record is returned, not swallowed: the caller decides what a lost row
//!   costs. This function never panics on one.

use serde_json::Value;
use std::path::Path;

use super::{classify_error, db, extract_friction_target};
use crate::cli::write_lock::lock_root;
use crate::librarian::current_project::{
    is_linked_worktree, lookup_git_root, worktree_main_root, CurrentProject,
};

/// The prefix of a door row's `tool_name`. No MCP tool carries it.
const DOOR_PREFIX: &str = "call:";

/// Environment variable naming the external client or automation driving a CLI door call
/// (`codescout box`, `codescout call`, `codescout doc`, `codescout py`).
pub const CLIENT_ENV: &str = "CODESCOUT_CLIENT";

/// Environment variable naming an internal helper (such as a companion hook) calling a CLI door
/// on behalf of a harness rather than as an agent's own call.
pub const CALLER_ENV: &str = "CODESCOUT_CALLER";

/// Default `tool_calls.client_name` of an unlabelled door call outside any agent harness.
pub const DEFAULT_DOOR_CLIENT: &str = "door";

/// Reserved `tool_calls.client_name` labels of interactive native agent harnesses on door rows.
pub const HARNESS_DOOR_CLIENTS: &[&str] = &["door:agy", "door:claude-code", "door:codex"];

/// Maximum length in characters of a door client label.
// cap-class: NOT_A_CAP — bounds the length of a client label stored in a usage row; a longer or malformed env value falls back instead of failing the CLI call, and no result is shortened
const CLIENT_MAX: usize = 64;

static PROCESS_CLIENT_OVERRIDE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Record the process-wide `--client <name>` CLI override parsed at startup.
pub fn set_process_client_override(client: Option<String>) {
    if let Some(clean) = clean_door_client(client.as_deref()) {
        let _ = PROCESS_CLIENT_OVERRIDE.set(clean);
    }
}

/// The `--client <name>` CLI override set at process startup, if any.
pub fn process_client_override() -> Option<&'static str> {
    PROCESS_CLIENT_OVERRIDE.get().map(String::as_str)
}

/// Validate a `--client <name>` flag value: trimmed, 1..=[`CLIENT_MAX`] ASCII letters, digits,
/// or `: _ . - /`.
pub fn parse_door_client(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("--client cannot be empty".to_string());
    }
    if name.chars().count() > CLIENT_MAX {
        return Err(format!("--client exceeds {CLIENT_MAX} characters"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '-' | '/'))
    {
        return Err(
            "--client must contain only ASCII letters, digits, or `:`, `_`, `.`, `-`, `/`"
                .to_string(),
        );
    }
    Ok(name.to_string())
}

fn clean_door_client(raw: Option<&str>) -> Option<String> {
    raw.and_then(|s| parse_door_client(s).ok())
}

/// Resolve the `tool_calls.client_name` of a CLI door call without touching `std::env`.
///
/// Precedence:
/// 1. Explicit `--client <name>` CLI flag (`cli_client`)
/// 2. Explicit `CODESCOUT_CLIENT` environment variable (`env_client`)
/// 3. `CODESCOUT_CALLER` helper tag (`caller`), stored as `door:<caller>` (e.g. `door:hook`)
/// 4. Unambiguous native agent harness (`door:agy`, `door:claude-code`, `door:codex`)
/// 5. [`DEFAULT_DOOR_CLIENT`] (`"door"`) for a person at a terminal or an unlabelled script.
#[allow(clippy::too_many_arguments)]
pub fn resolve_door_client(
    cli_client: Option<&str>,
    env_client: Option<&str>,
    caller: Option<&str>,
    agy_agent: Option<&str>,
    agy_conv: Option<&str>,
    agy_meta: Option<&str>,
    claude_sid: Option<&str>,
    codex_sid: Option<&str>,
) -> String {
    if let Some(explicit) = clean_door_client(cli_client) {
        return explicit;
    }
    if let Some(explicit) = clean_door_client(env_client) {
        return explicit;
    }
    if let Some(helper) = clean_door_client(caller) {
        let stem = helper.strip_prefix("door:").unwrap_or(helper.as_str());
        let prefixed = format!("door:{stem}");
        let candidate = if HARNESS_DOOR_CLIENTS.contains(&prefixed.as_str()) {
            format!("door:caller:{stem}")
        } else {
            prefixed
        };
        return candidate.chars().take(CLIENT_MAX).collect();
    }
    use crate::cli::boxes::core::{Agy, Session};
    match Agy::from_vars(
        agy_agent.map(str::to_string),
        agy_conv.map(str::to_string),
        agy_meta.map(str::to_string),
    ) {
        Agy::Root(id) if Session::valid_owner_id(&id) => "door:agy".to_string(),
        Agy::Root(_) | Agy::Unreadable => DEFAULT_DOOR_CLIENT.to_string(),
        Agy::Absent => {
            let claude = claude_sid.map(str::trim).filter(|s| !s.is_empty());
            let codex = codex_sid.map(str::trim).filter(|s| !s.is_empty());
            match (claude, codex) {
                (Some(id), None) if !id.starts_with("_codex-") => "door:claude-code".to_string(),
                (None, Some(id)) if Session::valid_owner_id(id) => "door:codex".to_string(),
                _ => DEFAULT_DOOR_CLIENT.to_string(),
            }
        }
    }
}

/// Resolve the `tool_calls.client_name` of a live CLI door process from [`process_client_override`]
/// and the process environment.
pub fn door_client_from_env() -> String {
    let var = |name: &str| std::env::var(name).ok();
    let env_client = var(CLIENT_ENV);
    let caller = var(CALLER_ENV);
    let agy_agent = var("ANTIGRAVITY_AGENT");
    let agy_conv = var("ANTIGRAVITY_CONVERSATION_ID");
    let agy_meta = var("ANTIGRAVITY_SOURCE_METADATA");
    let claude_sid = var("CLAUDE_CODE_SESSION_ID");
    let codex_sid = var("CODEX_SESSION_ID");
    resolve_door_client(
        process_client_override(),
        env_client.as_deref(),
        caller.as_deref(),
        agy_agent.as_deref(),
        agy_conv.as_deref(),
        agy_meta.as_deref(),
        claude_sid.as_deref(),
        codex_sid.as_deref(),
    )
}

/// Resolve the `tool_calls.cc_session_id` of a CLI door call without touching `std::env`, using
/// the same native harness precedence and conflict rules as `codescout box` ([`Session::from_native`])
/// and [`resolve_door_client`].
pub fn resolve_door_session_id(
    agy_agent: Option<&str>,
    agy_conv: Option<&str>,
    agy_meta: Option<&str>,
    claude_sid: Option<&str>,
    codex_sid: Option<&str>,
) -> Option<String> {
    use crate::cli::boxes::core::{Agy, Session};
    Session::from_native(
        claude_sid.map(|s| s.trim().to_string()),
        codex_sid.map(|s| s.trim().to_string()),
        Agy::from_vars(
            agy_agent.map(str::to_string),
            agy_conv.map(str::to_string),
            agy_meta.map(str::to_string),
        ),
        None,
    )
    .native_id()
    .map(str::to_string)
}

/// Resolve the `tool_calls.cc_session_id` of a live CLI door process from its environment.
pub fn door_session_id_from_env() -> Option<String> {
    let var = |name: &str| std::env::var(name).ok();
    let agy_agent = var("ANTIGRAVITY_AGENT");
    let agy_conv = var("ANTIGRAVITY_CONVERSATION_ID");
    let agy_meta = var("ANTIGRAVITY_SOURCE_METADATA");
    let claude_sid = var("CLAUDE_CODE_SESSION_ID");
    let codex_sid = var("CODEX_SESSION_ID");
    resolve_door_session_id(
        agy_agent.as_deref(),
        agy_conv.as_deref(),
        agy_meta.as_deref(),
        claude_sid.as_deref(),
        codex_sid.as_deref(),
    )
}

/// The `tool_calls.tool_name` of a call made through the door: `call:<tool>`.
pub fn door_tool_name(tool: &str) -> String {
    format!("{DOOR_PREFIX}{tool}")
}

/// Whether a `tool_calls.tool_name` is a door row's, for a reader that reports tools: a door
/// row is a call, not a tool, so it has no place among a registry's prune candidates.
pub(crate) fn is_door_tool_name(name: &str) -> bool {
    name.starts_with(DOOR_PREFIX)
}

/// The prefix of a native row's `tool_name`: a harness's own `Read`, `Edit` or `Write`, recorded by
/// `codescout box at` after the call. No MCP tool carries it.
const NATIVE_PREFIX: &str = "native:";

/// Whether a `tool_calls.tool_name` is a native row's (`native:<Tool>`). Like a door row, it is a
/// call of another program, not a tool of this server, so a reader that reports tools leaves it out.
pub(crate) fn is_native_tool_name(name: &str) -> bool {
    name.starts_with(NATIVE_PREFIX)
}

/// The tool a `tool_calls.tool_name` stands for: `read_file` for `call:read_file`, and the name
/// itself for an MCP row. The error classifier keys some rules on the tool, and the write path
/// ([`record_call`]) classifies a door call by the tool it called; a reader that re-classifies the
/// stored rows (the backfill) must do the same, or a door row gets no family or another one.
pub(crate) fn underlying_tool(name: &str) -> &str {
    name.strip_prefix(DOOR_PREFIX).unwrap_or(name)
}

/// Classify a failed door call. A librarian-side recoverable error is mapped to the host
/// [`RecoverableError`](crate::error::RecoverableError) first, exactly as
/// `bridge_recoverable_error` does, so the row says what the MCP server's row would say.
///
/// The bridge takes its error by value and the caller here only holds a borrow, so the
/// mapping is rebuilt from the borrowed fields, for classification only.
fn classify_door_error(e: &anyhow::Error) -> (&'static str, String) {
    match e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>() {
        Some(lib) => {
            let host = match &lib.hint {
                Some(h) => {
                    crate::error::RecoverableError::with_hint(lib.message.clone(), h.clone())
                }
                None => crate::error::RecoverableError::new(lib.message.clone()),
            };
            classify_error(&host.into())
        }
        None => classify_error(e),
    }
}

/// Write one `call:<tool>` row for a door call, when the project already has a `usage.db`.
///
/// `project` is the door's resolved project. Its `abs_path` is the working directory or the
/// `--project` argument, which may be a subdirectory, so it names neither the database nor the
/// row. The root is the one the door locks for writes ([`lock_root`]): the nearest directory from
/// `abs_path` up to and including `git_root` that holds `.codescout/project.toml`, else `git_root`.
/// That is the server's root for a project activated at that directory, so the door writes where
/// the server writes for such a project:
/// - the row's `project_root` column is that root;
/// - the database is `<root>/.codescout/usage.db`, except for a linked worktree: when the root is
///   the worktree's own root (`git_root`), the database lives under the main checkout (`main_root`;
///   the worktree's `.codescout/` is deleted with it). A project nested inside a checkout (it has
///   its own `.codescout/project.toml`) keeps its own database, and the root's database is never
///   a fallback for it.
///
/// A workspace member that the server finds from a manifest has no `project.toml`, so its lock
/// root is the enclosing project's: the door (and `codescout py`, which passes the same root as
/// its project) writes into the enclosing project's database where the server writes into the
/// member's own, and the row's `project_root` is the enclosing project's root.
///
/// Returns `Ok(false)`, having written nothing and created nothing, when the database is not a
/// file; `Ok(true)` once the row is written. Any failure to open or write is an `Err`. The open
/// never creates the file, so a database removed after the existence check is an `Err` too, and
/// still not created.
///
/// The write is lean ([`db::open_db_door`]): the database is opened without schema work, one row
/// is inserted through [`db::insert_record`], and there is no retention sweep. The server's
/// `open_db` owns the schema and the sweep. Costs accepted for the door's speed, in plain words:
/// - the door syncs a restarted log header (`synchronous = NORMAL`) whenever a log
///   (`usage.db-wal`, found through the connection's own database path) exists and is larger than
///   0 bytes, and writes without sync only into a new or empty log, which has no old frames to
///   bring back. After an operating-system crash the door rows written after the server's last
///   synced commit may be lost;
/// - `usage.db-wal` and `usage.db-shm` stay on disk after a call, and a tool that copies only
///   `usage.db` misses the newest rows;
/// - the door never auto-checkpoints, neither at close nor when the log grows. It runs one synced,
///   truncating checkpoint after its INSERT when the log passes 4 MiB, so the log stays bounded
///   when only doors run (no server); that checkpoint never waits for a reader or a writer;
/// - a call that finds the write lock held for more than 250 ms returns an `Err` and drops its
///   row (the caller's answer does not change);
/// - a database whose schema is older than the INSERT (never opened by a current server) fails the
///   first INSERT; the door then opens the file once with [`db::open_db_waiting`] (the server's own
///   migration, at most [`REPAIR_WAIT`] for a lock) and writes the row. A file that stays locked
///   past that wait drops the row, as a lock does.
///
/// A database still in rollback-journal mode (an old file no server has opened since) does not
/// follow the settings above as described; every server open of `open_db` sets WAL again.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn record_call(
    project: &CurrentProject,
    tool: &str,
    input: &Value,
    started_at: &str,
    latency_ms: i64,
    cc_session_id: Option<&str>,
    result: &anyhow::Result<Value>,
    output_bytes: Option<i64>,
) -> anyhow::Result<bool> {
    record_call_with_client(
        project,
        tool,
        input,
        started_at,
        latency_ms,
        cc_session_id,
        result,
        output_bytes,
        None,
    )
}

/// [`record_call`] with an explicit `client_name` label (falling back to [`DEFAULT_DOOR_CLIENT`]
/// when `None` or blank).
#[allow(clippy::too_many_arguments)]
pub fn record_call_with_client(
    project: &CurrentProject,
    tool: &str,
    input: &Value,
    started_at: &str,
    latency_ms: i64,
    cc_session_id: Option<&str>,
    result: &anyhow::Result<Value>,
    output_bytes: Option<i64>,
    client_name: Option<&str>,
) -> anyhow::Result<bool> {
    let client_label =
        clean_door_client(client_name).unwrap_or_else(|| DEFAULT_DOOR_CLIENT.to_string());
    let (root, db_root) = roots_of(project);
    let db_root = db_root.as_path();
    if !db_root.join(".codescout").join("usage.db").is_file() {
        return Ok(false);
    }
    let waited = std::time::Instant::now();
    let wrote = with_schema_repair(db_root, || -> anyhow::Result<bool> {
        let conn = db::open_db_door(db_root)?;

        let (outcome, error_msg) = match result {
            Ok(_) => ("success", None),
            Err(e) => {
                let (outcome, msg) = classify_door_error(e);
                (outcome, Some(msg))
            }
        };
        let friction_target = if outcome == "success" {
            None
        } else {
            extract_friction_target(input)
        };
        // The underlying tool's name, not the row's `call:doc`: the families are keyed on the
        // tool whose message it is.
        let err_family = error_msg
            .as_deref()
            .and_then(|m| db::normalize_err_family(tool, m));
        let input_json = serde_json::to_string(input).ok();
        let project_root_str = root.to_string_lossy().to_string();
        let session_id = format!("door-{}", std::process::id());
        // The process exit, for a run only (`codescout box`, `codescout py`): a success is 0
        // and a run says its own number. A `codescout call` stores none, for a success and an
        // error alike: it ends with exit 1 on an error, but this writer does not know it, and a
        // 0 for successes only would give a failed / recorded rate of 0% for the tool. NULL
        // reads "not recorded", never "passed".
        let exit = if matches!(tool, "box" | "py") {
            match result {
                Ok(_) => Some(0),
                Err(e) => e.downcast_ref::<RunExit>().map(|r| i64::from(r.code)),
            }
        } else {
            None
        };

        let output_json = result
            .as_ref()
            .ok()
            .and_then(|v| v.get("output_summary"))
            .and_then(|summary| serde_json::to_string(summary).ok());
        // `output_bytes` is the length of what the caller printed, named by the caller; NULL
        // reads "not recorded".
        db::insert_record(
            &conn,
            &door_tool_name(tool),
            latency_ms,
            outcome,
            false,
            error_msg.as_deref(),
            // The sha and its dirty bit as one value, measured, never assumed.
            db::BuildProvenance::current(),
            None,
            &session_id,
            input_json.as_deref(),
            output_json.as_deref(),
            cc_session_id.filter(|s| !s.is_empty()),
            friction_target.as_deref(),
            None,
            err_family,
            Some(project_root_str.as_str()),
            Some(started_at),
            None,
            db::BufferLinkage::default(),
            None,
            db::MeasurementLinkage {
                command_exit: exit,
                client_name: Some(client_label.as_str()),
                output_bytes,
                ..db::MeasurementLinkage::default()
            },
        )?;
        // Best effort: the row is written, so nothing here fails the call. The log is the one the
        // connection has open, so a symbolic link to the database gives the target's log; a
        // connection that reports no path falls back to the log beside the database.
        let wal = db::door_wal_path(&conn)
            .unwrap_or_else(|| db_root.join(".codescout").join("usage.db-wal"));
        db::door_checkpoint_if_wal_large(&conn, &wal, db::DOOR_WAL_CHECKPOINT_BYTES);
        Ok(true)
    });
    // The row is lost: leave the line the server's recorder leaves, so a probe that counts the log
    // sees door drops too. The caller still gets the `Err`.
    if let Err(e) = &wrote {
        note_dropped_door_row(
            db_root,
            &door_tool_name(tool),
            started_at,
            e,
            waited.elapsed(),
        );
    }
    wrote
}

/// The longest argument a run's row keeps, in characters.
// cap-class: NOT_A_CAP — bounds each argument stored in a usage row; the run itself gets every argument whole, and a cut argument ends in `…` in the row, so no result is shortened
const ARG_CAP: usize = 1000;
/// The most arguments a run's row keeps. A run with more keeps the first `ARG_COUNT_CAP` and one
/// marker that says how many were left out.
// cap-class: NOT_A_CAP — bounds the number of arguments stored in a usage row; the run itself gets every argument, and the row ends in a marker that counts the ones left out, so no result is shortened
const ARG_COUNT_CAP: usize = 64;
/// The longest reason a failed run's row keeps, in characters.
// cap-class: NOT_A_CAP — bounds the one-line reason stored in a usage row; the run's own output reaches the caller whole, so no result is shortened
const REASON_CAP: usize = 400;

/// The longest the door waits for a lock while it brings a file to its build ([`with_schema_repair`]).
/// A door call that finds the file current waits 250 ms at most, as before.
// cap-class: NOT_A_CAP — a wait for another process; no row, listing or result is shortened
const REPAIR_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// Run `write`. When it fails because `usage.db` is behind this build (no server of this build has
/// opened the file since a column was added to [`db::insert_record`]), open the file once through
/// [`db::open_db_waiting`], which migrates it, and run `write` once more. On 2026-12-04 a rebuilt
/// release binary found such a file and every door row of every session was lost for 81 minutes.
/// Any other failure goes back unchanged. A repair that fails (a lock held longer than
/// [`REPAIR_WAIT`]) is not reported: the second `write` names what is still wrong.
fn with_schema_repair<T>(
    db_root: &Path,
    write: impl Fn() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    match write() {
        Err(first) if db::is_old_schema_error(&first) => {
            drop(db::open_db_waiting(db_root, REPAIR_WAIT));
            write()
        }
        done => done,
    }
}

/// Append one line to `<db_root>/.codescout/usage-dropped-rows.log` for a door or native row (its
/// `tool_calls.tool_name` is `row_tool`) that was not written. Best effort, and never creating a
/// directory: the caller found `usage.db` in that folder, so the folder exists, and a line that
/// cannot be written is lost without a word (the `WARN` the caller prints is the other sink).
fn note_dropped_door_row(
    db_root: &Path,
    row_tool: &str,
    started_at: &str,
    error: &anyhow::Error,
    waited: std::time::Duration,
) {
    use std::io::Write;
    let dir = db_root.join(".codescout");
    if !dir.is_dir() {
        return;
    }
    let chain = format!("{error:#}").replace(['\n', '\r', '\t'], " ");
    let line = super::dropped_row_line(
        started_at,
        row_tool,
        None,
        &chain,
        std::process::id(),
        &super::build_label(),
        waited.as_millis(),
    );
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("usage-dropped-rows.log"))
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// [`record_call`] for a caller that has a directory and no catalog: `codescout py` and
/// `codescout box` run before, and without, the tool context the door builds.
///
/// The project is made from `root` alone, the way `current_project::resolve` makes it for the
/// door, minus the umbrella (which [`record_call`] never reads): the git root is the nearest
/// ancestor with a `.git`, else `root`; a linked worktree names its main checkout. So the row goes
/// where a door row of the same project goes, and `Ok(false)` means there is no `usage.db`, with
/// nothing written and nothing created.
#[cfg(test)]
pub fn record_run(
    root: &Path,
    tool: &str,
    input: &Value,
    started_at: &str,
    latency_ms: i64,
    cc_session_id: Option<&str>,
    result: &anyhow::Result<Value>,
) -> anyhow::Result<bool> {
    record_run_with_client(
        root,
        tool,
        input,
        started_at,
        latency_ms,
        cc_session_id,
        result,
        None,
    )
}

/// [`record_run`] with an explicit `client_name` label (falling back to [`DEFAULT_DOOR_CLIENT`]
/// when `None` or blank).
#[allow(clippy::too_many_arguments)]
pub fn record_run_with_client(
    root: &Path,
    tool: &str,
    input: &Value,
    started_at: &str,
    latency_ms: i64,
    cc_session_id: Option<&str>,
    result: &anyhow::Result<Value>,
    client_name: Option<&str>,
) -> anyhow::Result<bool> {
    // The bytes a run printed, when it names them in its result (a box run does: `output_bytes`
    // is the length of its stdout). A result without the key records none.
    let output_bytes = result
        .as_ref()
        .ok()
        .and_then(|v| v.get("output_bytes"))
        .and_then(Value::as_i64);
    record_call_with_client(
        &project_of(root),
        tool,
        input,
        started_at,
        latency_ms,
        cc_session_id,
        result,
        output_bytes,
        client_name,
    )
}

/// The project a run at `root` records into, made the way [`record_run`] describes.
fn project_of(root: &Path) -> CurrentProject {
    let git_root = lookup_git_root(root).unwrap_or_else(|| root.to_path_buf());
    let main_root = if is_linked_worktree(&git_root) {
        worktree_main_root(&git_root)
    } else {
        None
    };
    CurrentProject {
        abs_path: root.to_path_buf(),
        git_root,
        main_root,
        umbrella: None,
    }
}

/// The root a row of `project` names in its `project_root` column, and the root whose
/// `.codescout/usage.db` takes the row, by the rule [`record_call`] states.
fn roots_of(project: &CurrentProject) -> (std::path::PathBuf, std::path::PathBuf) {
    let root = lock_root(project);
    let db_root = if root == project.git_root {
        project.main_root.clone().unwrap_or_else(|| root.clone())
    } else {
        root.clone()
    };
    (root, db_root)
}

/// Whether a run at `root` has a `usage.db` to record into ([`record_run`]'s rule): a caller that
/// must do nothing in a project no codescout server has served asks it first.
pub(crate) fn has_usage_db(root: &Path) -> bool {
    let (_, db_root) = roots_of(&project_of(root));
    db_root.join(".codescout").join("usage.db").is_file()
}

/// Write one `native:<tool>` row for a harness's native `Read`, `Edit` or `Write` that
/// `codescout box at` ran after, when the project already has a `usage.db`.
///
/// The root rule and the never-create rule are [`record_run`]'s: `root` is the file's git root (a
/// linked worktree writes into its main checkout's database), and `Ok(false)` means there is no
/// `usage.db`, with nothing written and nothing created. The row: `input_json` is
/// `{"path": rel_path}`, `outcome` is `success` (the hook runs after a call that succeeded),
/// `cc_session_id` is `principal` and `agent_id` is `agent_id`, the spelling the MCP server's
/// recorder stores for the same principal (the composed `<session>/<agent>` and its agent half), so
/// a reader grouping by the pair puts a subagent's MCP calls and native calls together.
/// `deliveries_json` is `deliveries` as the recorder serializes them (`[]` when none was due), and
/// the build provenance is the binary's own, as a door row's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_native(
    root: &Path,
    tool: &str,
    rel_path: &str,
    started_at: &str,
    latency_ms: i64,
    principal: &str,
    agent_id: Option<&str>,
    deliveries: &[super::deliveries::DeliveryRecord],
) -> anyhow::Result<bool> {
    let (row_root, db_root) = roots_of(&project_of(root));
    if !db_root.join(".codescout").join("usage.db").is_file() {
        return Ok(false);
    }
    let tool_name = format!("{NATIVE_PREFIX}{tool}");
    let waited = std::time::Instant::now();
    let wrote = with_schema_repair(&db_root, || -> anyhow::Result<bool> {
        let conn = db::open_db_door(&db_root)?;
        let input_json = serde_json::to_string(&serde_json::json!({ "path": rel_path })).ok();
        let deliveries_json = super::deliveries::to_column(&Some(deliveries.to_vec()));
        let project_root_str = row_root.to_string_lossy().to_string();
        let session_id = format!("native-{}", std::process::id());
        db::insert_record(
            &conn,
            &tool_name,
            latency_ms,
            "success",
            false,
            None,
            db::BuildProvenance::current(),
            None,
            &session_id,
            input_json.as_deref(),
            None,
            Some(principal).filter(|s| !s.is_empty()),
            None,
            None,
            None,
            Some(project_root_str.as_str()),
            Some(started_at),
            agent_id.filter(|s| !s.is_empty()),
            db::BufferLinkage::default(),
            None,
            db::MeasurementLinkage {
                deliveries_json: deliveries_json.as_deref(),
                client_name: Some("native"),
                ..db::MeasurementLinkage::default()
            },
        )?;
        let wal = db::door_wal_path(&conn)
            .unwrap_or_else(|| db_root.join(".codescout").join("usage.db-wal"));
        db::door_checkpoint_if_wal_large(&conn, &wal, db::DOOR_WAL_CHECKPOINT_BYTES);
        Ok(true)
    });
    if let Err(e) = &wrote {
        note_dropped_door_row(&db_root, &tool_name, started_at, e, waited.elapsed());
    }
    wrote
}

/// The error a run that exits non-zero hands [`record_call`]. Its text is `exit code <N>: <reason>`,
/// or `exit code <N>` when the reason is blank, and that text is what the row stores in
/// `error_msg`. The type exists so that [`record_call`] reads the number from `code` and does not
/// parse it back out of the text.
#[derive(Debug)]
pub struct RunExit {
    pub code: i32,
    pub reason: String,
}

impl std::fmt::Display for RunExit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.reason.is_empty() {
            write!(f, "exit code {}", self.code)
        } else {
            write!(f, "exit code {}: {}", self.code, self.reason)
        }
    }
}

impl std::error::Error for RunExit {}

/// The result a finished run hands [`record_call`]: `Ok` for exit code 0, else a [`RunExit`]. The
/// reason is one line (whitespace runs become one space) of at most 400 characters.
pub fn run_result(code: i32, reason: &str) -> anyhow::Result<Value> {
    if code == 0 {
        return Ok(serde_json::json!({ "code": 0 }));
    }
    let reason: String = reason
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(REASON_CAP)
        .collect();
    Err(anyhow::Error::new(RunExit { code, reason }))
}

/// The arguments of a run as its row keeps them. An argument of more than 1,000 characters is cut
/// to 1,000 and ends in `…`, so a verb given a 50 KB `--body` does not put 50 KB into `usage.db`.
/// A run of more than [`ARG_COUNT_CAP`] arguments keeps the first ones and ends in one marker,
/// `…and N more`, so a call with 50,000 arguments does not put them all there either.
pub fn capped_args(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = args
        .iter()
        .take(ARG_COUNT_CAP)
        .map(|a| {
            if a.chars().count() > ARG_CAP {
                let mut cut: String = a.chars().take(ARG_CAP).collect();
                cut.push('…');
                cut
            } else {
                a.clone()
            }
        })
        .collect();
    if args.len() > ARG_COUNT_CAP {
        out.push(format!("…and {} more", args.len() - ARG_COUNT_CAP));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::RecoverableError;
    use crate::librarian::tools::LibrarianRecoverableError;
    use rusqlite::{Connection, OpenFlags};
    use serde_json::json;
    use std::path::{Path, PathBuf};

    #[derive(Debug)]
    struct Row {
        tool_name: String,
        outcome: String,
        error_msg: Option<String>,
        err_family: Option<String>,
        input_json: Option<String>,
        cc_session_id: Option<String>,
        session_id: Option<String>,
        project_root: Option<String>,
        latency_ms: i64,
        started_at: Option<String>,
        client_name: Option<String>,
        overflowed: i64,
        command_exit: Option<i64>,
    }

    /// A root with a real `.codescout/usage.db` in it: the door writes only into a database a
    /// server has already created and migrated, so the fixture has one made the way the server
    /// makes it (`open_db`).
    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        seed_db(dir.path());
        dir
    }

    /// The database exists because a server created it: `open_db` makes the directory, the
    /// tables and the migrations, then the connection is dropped.
    fn seed_db(root: &Path) {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        drop(db::open_db(root).unwrap());
    }

    fn rows(root: &Path) -> Vec<Row> {
        let conn = Connection::open_with_flags(
            root.join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT tool_name, outcome, error_msg, err_family, input_json, cc_session_id, \
                 session_id, project_root, latency_ms, started_at, client_name, overflowed, \
                 command_exit \
                 FROM tool_calls ORDER BY id",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok(Row {
                tool_name: r.get(0)?,
                outcome: r.get(1)?,
                error_msg: r.get(2)?,
                err_family: r.get(3)?,
                input_json: r.get(4)?,
                cc_session_id: r.get(5)?,
                session_id: r.get(6)?,
                project_root: r.get(7)?,
                latency_ms: r.get(8)?,
                started_at: r.get(9)?,
                client_name: r.get(10)?,
                overflowed: r.get(11)?,
                command_exit: r.get(12)?,
            })
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
    }

    fn project_at(root: &Path) -> CurrentProject {
        CurrentProject {
            abs_path: root.to_path_buf(),
            git_root: root.to_path_buf(),
            main_root: None,
            umbrella: None,
        }
    }

    fn call(root: &Path, session: Option<&str>, result: anyhow::Result<Value>) -> bool {
        record_call(
            &project_at(root),
            "doc",
            &json!({"action": "get", "id": "x"}),
            "2026-11-18 10:00:00.000",
            7,
            session,
            &result,
            None,
        )
        .unwrap()
    }

    #[test]
    fn a_success_writes_one_call_doc_row() {
        let dir = fixture();
        let input = json!({"action": "get", "id": "x"});
        let wrote = record_call(
            &project_at(dir.path()),
            "doc",
            &input,
            "2026-11-18 10:00:00.000",
            7,
            Some("s1"),
            &Ok(json!({"id": "x"})),
            None,
        )
        .unwrap();
        assert!(wrote);
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        assert_eq!(r.tool_name, "call:doc");
        assert_eq!(r.outcome, "success");
        assert_eq!(r.error_msg, None);
        let stored: Value = serde_json::from_str(r.input_json.as_deref().unwrap()).unwrap();
        assert_eq!(stored, input);
        assert_eq!(r.cc_session_id.as_deref(), Some("s1"));
        assert!(
            r.session_id.as_deref().unwrap().starts_with("door-"),
            "{r:?}"
        );
        assert_eq!(
            r.project_root.as_deref(),
            Some(dir.path().to_string_lossy().as_ref())
        );
        assert_eq!(r.latency_ms, 7);
        assert_eq!(r.started_at.as_deref(), Some("2026-11-18 10:00:00.000"));
        assert_eq!(
            r.client_name.as_deref(),
            Some("door"),
            "the door names itself"
        );
        assert_eq!(r.overflowed, 0);
    }

    #[test]
    fn a_recoverable_error_is_told_from_a_plain_error() {
        let dir = fixture();
        call(
            dir.path(),
            None,
            Err(RecoverableError::with_hint("m", "h").into()),
        );
        call(dir.path(), None, Err(anyhow::anyhow!("boom")));
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].outcome, "recoverable_error");
        assert_eq!(rows[1].outcome, "error");
        // `RecoverableError`'s Display appends the hint; the message is its prefix.
        assert!(
            rows[0].error_msg.as_deref().unwrap().starts_with('m'),
            "{rows:?}"
        );
        assert_eq!(rows[1].error_msg.as_deref(), Some("boom"));
    }

    #[test]
    fn a_librarian_recoverable_error_counts_as_recoverable() {
        // Passed unbridged: `record_call` bridges, so this does not depend on the caller.
        let dir = fixture();
        call(dir.path(), None, Err(LibrarianRecoverableError::new("m")));
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].outcome, "recoverable_error");
        assert_eq!(rows[0].error_msg.as_deref(), Some("m"));
    }

    /// A librarian error with a hint is stored as the MCP server's row stores the same error: the
    /// host error's text, which carries the hint. The test compares with that mapping and not with
    /// a literal, so it keeps agreeing if the text changes; its last line only rules out a row that
    /// lost the hint.
    #[test]
    fn a_librarian_error_with_a_hint_is_stored_as_the_mcp_row_stores_it() {
        let dir = fixture();
        call(
            dir.path(),
            None,
            Err(LibrarianRecoverableError::with_hint("m", "h")),
        );
        let (outcome, msg) = classify_error(&crate::librarian::adapter::bridge_recoverable_error(
            LibrarianRecoverableError::with_hint("m", "h"),
        ));
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].outcome, outcome);
        assert_eq!(rows[0].error_msg.as_deref(), Some(msg.as_str()));
        assert!(
            rows[0].error_msg.as_deref().unwrap().contains('h'),
            "the stored text lost the hint: {rows:?}"
        );
    }

    /// Limit: no rule of `normalize_err_family` reads the tool name for this message, so
    /// replacing `"doc"` by `"call:doc"` in `record_call` survives this test. It pins that the
    /// family is derived at all, and equals the one derived for the underlying tool.
    #[test]
    fn the_err_family_is_derived_with_the_underlying_tool_name() {
        let dir = fixture();
        let msg =
            "File writes are disabled for this project. To write somewhere else, pass workspace=x";
        call(dir.path(), None, Err(anyhow::anyhow!(msg)));
        let rows = rows(dir.path());
        let expected = db::normalize_err_family("doc", msg);
        assert!(expected.is_some(), "the message must name a known family");
        assert_eq!(rows[0].err_family.as_deref(), expected, "{rows:?}");
    }

    #[test]
    fn an_empty_session_id_is_null() {
        let dir = fixture();
        call(dir.path(), Some(""), Ok(json!({})));
        call(dir.path(), None, Ok(json!({})));
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].cc_session_id, None, "Some(\"\") must be NULL");
        assert_eq!(rows[1].cc_session_id, None);
    }

    #[test]
    fn a_failure_to_write_is_returned() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::write(
            dir.path().join(".codescout").join("usage.db"),
            b"not a sqlite file",
        )
        .unwrap();
        let out = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        assert!(out.is_err(), "a database that cannot be written is an Err");
    }

    #[test]
    fn no_database_means_no_row_and_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let wrote = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            Some("s1"),
            &Ok(json!({})),
            None,
        )
        .unwrap();
        assert!(!wrote);
        assert!(!dir.path().join(".codescout").join("usage.db").exists());
        assert!(
            !dir.path().join(".codescout").exists(),
            "the door must not create .codescout/"
        );
    }

    #[test]
    fn a_linked_worktree_writes_into_the_main_checkout() {
        let base = tempfile::tempdir().unwrap();
        let main = base.path().join("main");
        let wt: PathBuf = base.path().join("wt");
        let sub = wt.join("docs");
        std::fs::create_dir_all(&sub).unwrap();
        seed_db(&main);
        // What `current_project::resolve` makes of a door run from `<wt>/docs`.
        let project = CurrentProject {
            abs_path: sub.clone(),
            git_root: wt.clone(),
            main_root: Some(main.clone()),
            umbrella: None,
        };

        let wrote = record_call(
            &project,
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            Some("s1"),
            &Ok(json!({"id": "x"})),
            None,
        )
        .unwrap();
        assert!(wrote);

        let in_main = rows(&main);
        assert_eq!(in_main.len(), 1, "{in_main:?}");
        assert_eq!(
            in_main[0].project_root.as_deref(),
            Some(wt.to_string_lossy().as_ref()),
            "the row names the worktree root, not the main checkout or the subdirectory"
        );
        assert!(
            !wt.join(".codescout").exists() && !sub.join(".codescout").exists(),
            "nothing is written in the worktree"
        );
    }

    /// A directory `record_run` can resolve: a `.git` directory marks the repository root, so the
    /// result does not depend on where the system's temporary folder lies.
    fn git_fixture() -> tempfile::TempDir {
        let dir = fixture();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        dir
    }

    // mutation: record the row under the bare tool name `box`, or skip `record_call`.
    #[test]
    fn record_run_writes_a_call_row_in_the_roots_database() {
        let dir = git_fixture();
        let input = json!({"key": "k", "verb": "v", "args": []});
        let wrote = record_run(
            dir.path(),
            "box",
            &input,
            "2026-11-21 10:00:00.000",
            9,
            Some("s1"),
            &Ok(json!({"code": 0})),
        )
        .unwrap();
        assert!(wrote);
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        assert_eq!(r.tool_name, "call:box");
        assert_eq!(r.outcome, "success");
        let stored: Value = serde_json::from_str(r.input_json.as_deref().unwrap()).unwrap();
        assert_eq!(stored, input);
        assert_eq!(r.cc_session_id.as_deref(), Some("s1"));
        assert_eq!(
            r.project_root.as_deref(),
            Some(dir.path().to_string_lossy().as_ref())
        );
    }

    #[test]
    fn record_run_persists_output_summary_into_output_json_and_leaves_absent_null() {
        let dir = git_fixture();
        let input = json!({"key": "k", "verb": "add", "args": []});
        let summary = json!({"preview": "2026-12-22-x", "truncated": false, "notes": ["ok"]});
        assert!(record_run(
            dir.path(),
            "box",
            &input,
            "2026-12-22 10:00:00.000",
            9,
            Some("s1"),
            &Ok(json!({"code": 0, "output_bytes": 12, "output_summary": summary})),
        )
        .unwrap());
        assert!(record_run(
            dir.path(),
            "box",
            &input,
            "2026-12-22 10:00:01.000",
            9,
            Some("s1"),
            &Ok(json!({"code": 0, "output_bytes": 0})),
        )
        .unwrap());
        let conn = Connection::open_with_flags(
            dir.path().join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let mut stmt = conn
            .prepare("SELECT output_json FROM tool_calls ORDER BY id")
            .unwrap();
        let stored: Vec<Option<String>> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(stored.len(), 2);
        let parsed: Value = serde_json::from_str(stored[0].as_deref().unwrap()).unwrap();
        assert_eq!(parsed, summary);
        assert!(stored[1].is_none(), "{stored:?}");
    }

    /// The `output_bytes` column of every row, oldest first.
    fn output_bytes_of(root: &Path) -> Vec<Option<i64>> {
        let conn = Connection::open_with_flags(
            root.join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let mut stmt = conn
            .prepare("SELECT output_bytes FROM tool_calls ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    // mutation: leave `output_bytes` out of the measurement, or read it from another key.
    #[test]
    fn a_door_row_records_the_bytes_of_its_stdout_when_the_result_names_them() {
        let dir = git_fixture();
        let input = json!({"key": "k", "verb": "open", "args": []});
        for result in [json!({"code": 0, "output_bytes": 1234}), json!({"code": 0})] {
            record_run(
                dir.path(),
                "box",
                &input,
                "2026-11-28 10:00:00.000",
                9,
                Some("s1"),
                &Ok(result),
            )
            .unwrap();
        }
        assert_eq!(output_bytes_of(dir.path()), vec![Some(1234), None]);
    }

    // mutation: build the project with `main_root: None`, so a worktree writes into its own folder.
    #[test]
    fn record_run_of_a_linked_worktree_writes_to_the_main_checkouts_database() {
        let base = tempfile::tempdir().unwrap();
        let main = base.path().join("main");
        let wt = base.path().join("wt");
        seed_db(&main);
        std::fs::create_dir_all(main.join(".git").join("worktrees").join("wt")).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", main.join(".git/worktrees/wt").display()),
        )
        .unwrap();

        let wrote = record_run(
            &wt,
            "py",
            &json!({"script": "a.py", "args": []}),
            "2026-11-21 10:00:00.000",
            1,
            None,
            &Ok(json!({"code": 0})),
        )
        .unwrap();
        assert!(wrote);
        let in_main = rows(&main);
        assert_eq!(in_main.len(), 1, "{in_main:?}");
        assert_eq!(in_main[0].tool_name, "call:py");
        assert_eq!(
            in_main[0].project_root.as_deref(),
            Some(wt.to_string_lossy().as_ref())
        );
        assert!(
            !wt.join(".codescout").exists(),
            "nothing is written in the worktree"
        );
    }

    // mutation: create the database or its folder when it is missing.
    #[test]
    fn record_run_without_a_database_writes_nothing_and_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let wrote = record_run(
            dir.path(),
            "box",
            &json!({}),
            "2026-11-21 10:00:00.000",
            1,
            None,
            &Ok(json!({"code": 0})),
        )
        .unwrap();
        assert!(!wrote);
        assert!(!dir.path().join(".codescout").exists());
    }

    // mutation: drop the reason, keep it on several lines, or skip the 400-character cut.
    #[test]
    fn a_nonzero_exit_is_an_error_row_with_the_code_and_the_reason() {
        assert!(run_result(0, "ignored").is_ok());

        let dir = git_fixture();
        let long = format!(
            "{}\n{}\n{}",
            "a".repeat(200),
            "b".repeat(200),
            "c".repeat(200)
        );
        for (code, reason) in [(2, "NOT DONE — x"), (1, "  "), (3, long.as_str())] {
            record_run(
                dir.path(),
                "box",
                &json!({}),
                "2026-11-21 10:00:00.000",
                1,
                None,
                &run_result(code, reason),
            )
            .unwrap();
        }
        let rows = rows(dir.path());
        assert!(rows.iter().all(|r| r.outcome == "error"), "{rows:?}");
        assert_eq!(
            rows[0].error_msg.as_deref(),
            Some("exit code 2: NOT DONE — x")
        );
        assert_eq!(rows[1].error_msg.as_deref(), Some("exit code 1"));
        let third = rows[2].error_msg.as_deref().unwrap();
        let reason = third.strip_prefix("exit code 3: ").unwrap();
        assert_eq!(reason.chars().count(), 400, "{third}");
        assert!(!reason.contains('\n'), "{third}");
        assert!(reason.starts_with(&"a".repeat(200)), "{third}");
    }

    // mutation: store no exit, or store the code of one run on the row of another.
    #[test]
    fn a_run_stores_its_exit_code_in_command_exit() {
        let dir = git_fixture();
        for (code, reason) in [(2, "NOT DONE — x"), (1, "  "), (0, "")] {
            record_run(
                dir.path(),
                "box",
                &json!({}),
                "2026-11-21 10:00:00.000",
                1,
                None,
                &run_result(code, reason),
            )
            .unwrap();
        }
        let rows = rows(dir.path());
        assert_eq!(
            rows.iter().map(|r| r.command_exit).collect::<Vec<_>>(),
            vec![Some(2), Some(1), Some(0)],
            "{rows:?}"
        );
        assert_eq!(
            rows[0].error_msg.as_deref(),
            Some("exit code 2: NOT DONE — x")
        );
        assert_eq!(rows[1].error_msg.as_deref(), Some("exit code 1"));
        assert_eq!(rows[2].error_msg, None);
    }

    // mutation: derive a run's `err_family` from the MCP error classifier again.
    #[test]
    fn a_run_whose_reason_reads_like_an_mcp_error_stores_no_err_family() {
        let dir = git_fixture();
        for tool in ["box", "py"] {
            record_run(
                dir.path(),
                tool,
                &json!({}),
                "2026-11-21 10:00:00.000",
                1,
                None,
                &run_result(1, "FileNotFoundError: No such file or directory: 'x'"),
            )
            .unwrap();
        }
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 2, "{rows:?}");
        for row in &rows {
            assert!(
                row.error_msg
                    .as_deref()
                    .is_some_and(|m| m.contains("No such file or directory")),
                "{row:?}"
            );
            assert_eq!(row.err_family, None, "{row:?}");
        }
    }

    // mutation: store 0 for every error, or NULL for a success.
    // mutation: store 0 for a success of a `call` row, or an exit for its error.
    #[test]
    fn a_door_call_that_is_not_a_run_stores_no_exit() {
        let dir = fixture();
        call(dir.path(), None, Err(anyhow::anyhow!("boom")));
        call(dir.path(), None, Ok(json!({})));
        let rows = rows(dir.path());
        // `codescout call doc` ends with exit 1 on an error and 0 on a success, but the recorder
        // does not know it. Storing 0 for a success only would make a reader's failed / recorded
        // rate 0% for every `call:doc` unit, so a call stores neither: not recorded.
        assert_eq!(rows[0].command_exit, None, "an error: not recorded");
        assert_eq!(rows[1].command_exit, None, "a success: not recorded either");
    }

    // mutation: leave the client label out of the INSERT.
    #[test]
    fn a_door_row_names_the_door_as_its_client() {
        let dir = fixture();
        call(dir.path(), None, Ok(json!({})));
        call(dir.path(), None, Err(anyhow::anyhow!("boom")));
        let rows = rows(dir.path());
        assert!(
            rows.iter()
                .all(|r| r.client_name.as_deref() == Some("door")),
            "{rows:?}"
        );
    }

    // mutation: return the arguments unchanged, or cut at a different length.
    #[test]
    fn capped_args_cut_a_long_argument_and_keep_the_rest() {
        let long = "x".repeat(50_000);
        let exact = "y".repeat(1000);
        let out = capped_args(&[long, exact.clone(), "short".to_string()]);
        assert_eq!(out[0].chars().count(), 1001);
        assert!(out[0].ends_with('…'));
        assert_eq!(out[1], exact);
        assert_eq!(out[2], "short");
    }

    // mutation: keep every argument; cap at a different count; drop the marker or miscount it.
    #[test]
    fn capped_args_keep_a_bounded_number_of_arguments_and_say_how_many_were_left_out() {
        let many: Vec<String> = (0..50_000).map(|i| i.to_string()).collect();
        let out = capped_args(&many);
        assert_eq!(out.len(), ARG_COUNT_CAP + 1);
        assert_eq!(&out[..ARG_COUNT_CAP], &many[..ARG_COUNT_CAP]);
        assert_eq!(
            out[ARG_COUNT_CAP],
            format!("…and {} more", 50_000 - ARG_COUNT_CAP)
        );
        // At the cap exactly, nothing is left out and there is no marker.
        let exact: Vec<String> = (0..ARG_COUNT_CAP).map(|i| i.to_string()).collect();
        assert_eq!(capped_args(&exact), exact);
        // One more argument: one left out.
        let one_over: Vec<String> = (0..=ARG_COUNT_CAP).map(|i| i.to_string()).collect();
        let out = capped_args(&one_over);
        assert_eq!(out.last().map(String::as_str), Some("…and 1 more"));
    }

    #[test]
    fn a_subdirectory_of_a_checkout_writes_into_the_checkout_root() {
        let dir = fixture();
        let sub = dir.path().join("docs/sub");
        std::fs::create_dir_all(&sub).unwrap();
        let project = CurrentProject {
            abs_path: sub.clone(),
            git_root: dir.path().to_path_buf(),
            main_root: None,
            umbrella: None,
        };
        let wrote = record_call(
            &project,
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        )
        .unwrap();
        assert!(wrote);
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].project_root.as_deref(),
            Some(dir.path().to_string_lossy().as_ref())
        );
        assert!(!sub.join(".codescout").exists());
    }

    fn count_rows(root: &Path) -> i64 {
        Connection::open_with_flags(
            root.join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap()
        .query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0))
        .unwrap()
    }

    /// A database the INSERT does not fit (a column it names is missing, here one that is not the
    /// newest) is repaired by the door once, through the server's `open_db`, and the row is
    /// written. Before 2026-12-04 the door returned the error and wrote nothing: that cost 81
    /// minutes of door rows when a rebuilt binary met a file no server of its build had opened.
    // mutation: leave the repair out of `with_schema_repair`; repair only the newest column.
    #[test]
    fn an_older_schema_is_repaired_and_the_row_is_written() {
        let dir = fixture();
        let path = dir.path().join(".codescout").join("usage.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("ALTER TABLE tool_calls DROP COLUMN client_name;")
            .unwrap();
        drop(conn);

        let out = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        assert!(matches!(out, Ok(true)), "{out:?}");

        let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(count_rows(dir.path()), 1, "the row is written");
        assert!(
            conn.prepare("SELECT client_name FROM tool_calls LIMIT 0")
                .is_ok(),
            "the repair added the column back"
        );
        let client: Option<String> = conn
            .query_row("SELECT client_name FROM tool_calls", [], |r| r.get(0))
            .unwrap();
        assert_eq!(client.as_deref(), Some("door"));
    }

    /// A writer that holds the lock longer than the door's 250 ms busy timeout makes the door
    /// give up: an `Err` well before 5 s, and no row afterwards.
    #[test]
    fn a_held_write_lock_drops_the_row_within_the_timeout() {
        let dir = fixture();
        let holder = Connection::open(dir.path().join(".codescout").join("usage.db")).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE;").unwrap();

        let started = std::time::Instant::now();
        let out = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        let elapsed = started.elapsed();
        holder.execute_batch("ROLLBACK;").unwrap();
        drop(holder);

        let err = out.expect_err("a held lock is an Err");
        assert!(
            format!("{err:#}").contains("locked"),
            "the error says the database is locked: {err:#}"
        );
        // The door waits 250 ms; `open_db` would wait 5 s. The bound sits between them, far above
        // scheduling jitter under load (one full run measured 2.19 s) and below the 5 s wait.
        assert!(
            elapsed < std::time::Duration::from_secs(4),
            "the door waited {elapsed:?}"
        );
        assert_eq!(count_rows(dir.path()), 0, "no row after the lock is gone");
    }

    /// The server leaves a line in `usage-dropped-rows.log` for a row it could not write; the door
    /// did not, so a probe that counts the file saw no drops while door rows were lost. The line
    /// carries the same fields: `started_at`, the `call:` tool name, `-` for no pin, the error,
    /// the process id, the build and the milliseconds the write waited.
    // mutation: leave the line out of `record_call`; leave it out of `record_run`; write the
    // tool name without its `call:` prefix; write the wait as 0.
    #[test]
    fn a_dropped_door_row_leaves_one_line_in_the_dropped_rows_log() {
        let log = |dir: &tempfile::TempDir| {
            std::fs::read_to_string(dir.path().join(".codescout").join("usage-dropped-rows.log"))
                .unwrap_or_default()
        };
        let held = |dir: &tempfile::TempDir| {
            let holder = Connection::open(dir.path().join(".codescout").join("usage.db")).unwrap();
            holder.execute_batch("BEGIN IMMEDIATE;").unwrap();
            holder
        };

        let dir = fixture();
        let holder = held(&dir);
        let out = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-11-22 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        holder.execute_batch("ROLLBACK;").unwrap();
        drop(holder);
        assert!(out.is_err());
        let text = log(&dir);
        assert_eq!(text.lines().count(), 1, "{text}");
        let f: Vec<&str> = text.trim_end().split('\t').collect();
        assert_eq!(f.len(), 7, "{text}");
        assert_eq!(f[0], "2026-11-22 10:00:00.000");
        assert_eq!(f[1], "call:doc");
        assert_eq!(f[2], "-");
        assert!(f[3].contains("locked"), "{text}");
        assert_eq!(f[4], std::process::id().to_string());
        assert!(
            f[6].parse::<u128>().unwrap() >= 200,
            "waited about 250 ms: {text}"
        );

        // A run of `codescout py` or `box` goes through `record_run`: the same line, its own tool.
        let dir = fixture();
        let holder = held(&dir);
        let out = record_run(
            dir.path(),
            "box",
            &json!({}),
            "2026-11-22 10:00:01.000",
            1,
            None,
            &Ok(json!({})),
        );
        holder.execute_batch("ROLLBACK;").unwrap();
        drop(holder);
        assert!(out.is_err());
        let text = log(&dir);
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("\tcall:box\t"), "{text}");
    }

    /// The file as a server of the build before `completeness_cause` left it: the table has every
    /// column but the newest one.
    fn one_column_behind(dir: &tempfile::TempDir) {
        Connection::open(dir.path().join(".codescout").join("usage.db"))
            .unwrap()
            .execute_batch("ALTER TABLE tool_calls DROP COLUMN completeness_cause;")
            .unwrap();
    }

    fn has_completeness_cause(dir: &tempfile::TempDir) -> bool {
        Connection::open_with_flags(
            dir.path().join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap()
        .prepare("SELECT completeness_cause FROM tool_calls LIMIT 0")
        .is_ok()
    }

    fn dropped_rows_log(dir: &tempfile::TempDir) -> String {
        std::fs::read_to_string(dir.path().join(".codescout").join("usage-dropped-rows.log"))
            .unwrap_or_default()
    }

    /// The first door call after a rebuild of the release binary reaches a file that no server of
    /// the new build has opened: on 2026-12-04 every door row of every session was lost for 81
    /// minutes. The call brings the file to its build once, through `open_db`, and writes its row.
    // mutation: leave the repair out of `record_call`; repair without the retry; retry without the
    // repair.
    #[test]
    fn a_door_call_on_a_database_one_column_behind_repairs_it_and_writes_its_row() {
        let dir = fixture();
        one_column_behind(&dir);
        assert!(!has_completeness_cause(&dir), "the fixture is behind");
        let wrote = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-12-04 12:23:36.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        assert!(matches!(wrote, Ok(true)), "{wrote:?}");
        assert_eq!(count_rows(dir.path()), 1);
        assert!(has_completeness_cause(&dir), "the column is back");
        assert_eq!(dropped_rows_log(&dir), "", "no row was dropped");
    }

    /// The native rows (`codescout box at`) write through the same lean connection and meet the
    /// same file.
    // mutation: leave the repair out of `record_native`.
    #[test]
    fn a_native_row_on_a_database_one_column_behind_repairs_it_and_writes_its_row() {
        let dir = fixture();
        one_column_behind(&dir);
        let wrote = record_native(
            dir.path(),
            "Read",
            "src/a.rs",
            "2026-12-04 12:23:36.000",
            1,
            "s1",
            None,
            &[],
        );
        assert!(matches!(wrote, Ok(true)), "{wrote:?}");
        assert_eq!(count_rows(dir.path()), 1);
        assert!(has_completeness_cause(&dir));
        assert_eq!(dropped_rows_log(&dir), "");
    }

    /// A file that is behind and locked: the repair waits a short, fixed time, not the server's 5 s,
    /// then the row is dropped with one line, as a lock drop is. The line names the error of the
    /// last attempt.
    // mutation: repair with `open_db` (it waits 5 s for the lock).
    #[test]
    fn a_database_behind_and_locked_drops_the_row_after_a_short_wait() {
        let dir = fixture();
        one_column_behind(&dir);
        let holder = Connection::open(dir.path().join(".codescout").join("usage.db")).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE;").unwrap();
        let started = std::time::Instant::now();
        let wrote = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-12-04 12:23:37.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        let took = started.elapsed();
        holder.execute_batch("ROLLBACK;").unwrap();
        drop(holder);
        assert!(wrote.is_err(), "{wrote:?}");
        assert!(took < std::time::Duration::from_secs(4), "waited {took:?}");
        let text = dropped_rows_log(&dir);
        assert_eq!(text.lines().count(), 1, "{text}");
        assert_eq!(count_rows(dir.path()), 0);
    }

    /// The door does not run the retention sweep: a row older than 30 days is still there after
    /// a door call.
    #[test]
    fn a_door_call_does_not_sweep() {
        let dir = fixture();
        let path = dir.path().join(".codescout").join("usage.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
             VALUES ('old_tool', datetime('now', '-40 days'), 10, 'success', 0)",
            [],
        )
        .unwrap();
        drop(conn);

        assert!(call(dir.path(), None, Ok(json!({}))));
        assert_eq!(count_rows(dir.path()), 2, "the old row and the door's row");
    }

    fn wal_len(root: &Path) -> u64 {
        std::fs::metadata(root.join(".codescout").join("usage.db-wal"))
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// With no other connection, door calls in a row keep the log bounded. Without the checkpoint
    /// every call leaves its frames in the log (about 18 KB per row, so about 27 MB after 1500
    /// calls); with it the log never passes the limit by more than one call's frames.
    #[test]
    fn the_wal_stays_bounded_over_many_door_rows() {
        let dir = fixture();
        let bound = db::DOOR_WAL_CHECKPOINT_BYTES + 128 * 1024;
        let mut largest = 0;
        for i in 0..1500 {
            assert!(call(dir.path(), None, Ok(json!({}))));
            let len = wal_len(dir.path());
            largest = largest.max(len);
            assert!(
                len <= bound,
                "call {i}: the log is {len} bytes, bound {bound}"
            );
        }
        assert!(
            largest > db::DOOR_WAL_CHECKPOINT_BYTES / 2,
            "the log never grew ({largest} bytes): the test proves nothing"
        );
        assert_eq!(count_rows(dir.path()), 1500, "a row was lost");
    }

    /// A checkpoint that cannot finish (a reader holds a snapshot from before the first door row)
    /// does not fail the call: the row is written, the answer is `Ok(true)`, and the call returns
    /// within the busy timeout plus a margin.
    #[test]
    fn a_checkpoint_that_cannot_finish_does_not_fail_the_call() {
        let dir = fixture();
        let reader = Connection::open(dir.path().join(".codescout").join("usage.db")).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM tool_calls;")
            .unwrap();
        let mut calls = 0;
        while wal_len(dir.path()) <= db::DOOR_WAL_CHECKPOINT_BYTES {
            assert!(call(dir.path(), None, Ok(json!({}))));
            calls += 1;
            assert!(calls < 2000, "the log never passed the limit");
        }
        let started = std::time::Instant::now();
        let wrote = record_call(
            &project_at(dir.path()),
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        );
        let elapsed = started.elapsed();
        reader.execute_batch("ROLLBACK;").unwrap();
        drop(reader);
        assert!(matches!(wrote, Ok(true)), "{wrote:?}");
        assert!(
            elapsed < std::time::Duration::from_millis(1500),
            "{elapsed:?}"
        );
        assert_eq!(count_rows(dir.path()), calls + 1);
    }

    /// A project nested in a checkout (it has its own `.codescout/project.toml` and its own
    /// database, as `crates/*/.codescout/usage.db` in this repository) records in its own
    /// database, with its own root in `project_root`: the server records for it there. The
    /// checkout's database takes no row.
    /// mutation: take the database root and the `project_root` from `git_root` again.
    #[test]
    fn a_sub_project_writes_into_its_own_database() {
        let root = fixture();
        let sub = root.path().join("crates/foo");
        std::fs::create_dir_all(sub.join(".codescout")).unwrap();
        std::fs::write(
            sub.join(".codescout").join("project.toml"),
            "[project]\nname = \"foo\"\n",
        )
        .unwrap();
        seed_db(&sub);
        let deep = sub.join("src");
        std::fs::create_dir_all(&deep).unwrap();

        // `--project <root>/crates/foo` and a working directory inside it resolve alike.
        for start in [&sub, &deep] {
            let project = CurrentProject {
                abs_path: start.clone(),
                git_root: root.path().to_path_buf(),
                main_root: None,
                umbrella: None,
            };
            let wrote = record_call(
                &project,
                "doc",
                &json!({}),
                "2026-11-18 10:00:00.000",
                1,
                None,
                &Ok(json!({})),
                None,
            )
            .unwrap();
            assert!(wrote);
        }

        let in_sub = rows(&sub);
        assert_eq!(in_sub.len(), 2, "{in_sub:?}");
        for row in &in_sub {
            assert_eq!(
                row.project_root.as_deref(),
                Some(sub.to_string_lossy().as_ref()),
                "the row names the sub-project"
            );
        }
        assert_eq!(
            count_rows(root.path()),
            0,
            "the checkout's database is untouched"
        );
    }

    /// A sub-project that has not been served has no database of its own: the call writes
    /// nothing, and the checkout's database does not take the row in its place.
    #[test]
    fn a_sub_project_without_a_database_leaves_the_root_database_alone() {
        let root = fixture();
        let sub = root.path().join("crates/foo");
        std::fs::create_dir_all(sub.join(".codescout")).unwrap();
        std::fs::write(
            sub.join(".codescout").join("project.toml"),
            "[project]\nname = \"foo\"\n",
        )
        .unwrap();
        let project = CurrentProject {
            abs_path: sub.clone(),
            git_root: root.path().to_path_buf(),
            main_root: None,
            umbrella: None,
        };
        let wrote = record_call(
            &project,
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        )
        .unwrap();
        assert!(!wrote);
        assert_eq!(
            count_rows(root.path()),
            0,
            "the checkout's database took the row"
        );
        assert!(!sub.join(".codescout").join("usage.db").exists());
    }

    /// In a linked worktree a nested sub-project has its own root (`root != git_root`) while
    /// `main_root` is set. The sub-project keeps its own database, as the server's rule gives it
    /// (`worktree_main_root` of the sub-project's directory is `None`): neither the main
    /// checkout's database nor the worktree root's database takes the row.
    /// mutation: use `main_root` whenever it is set.
    #[test]
    fn a_sub_project_inside_a_linked_worktree_writes_into_its_own_database() {
        let base = tempfile::tempdir().unwrap();
        let main = base.path().join("main");
        let wt = base.path().join("wt");
        let sub = wt.join("crates/foo");
        std::fs::create_dir_all(&sub).unwrap();
        seed_db(&main);
        seed_db(&wt);
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/wt\n", main.display()),
        )
        .unwrap();
        std::fs::create_dir_all(sub.join(".codescout")).unwrap();
        std::fs::write(
            sub.join(".codescout").join("project.toml"),
            "[project]\nname = \"foo\"\n",
        )
        .unwrap();
        seed_db(&sub);
        let project = CurrentProject {
            abs_path: sub.clone(),
            git_root: wt.clone(),
            main_root: Some(main.clone()),
            umbrella: None,
        };

        let wrote = record_call(
            &project,
            "doc",
            &json!({}),
            "2026-11-18 10:00:00.000",
            1,
            None,
            &Ok(json!({})),
            None,
        )
        .unwrap();
        assert!(wrote);

        let in_sub = rows(&sub);
        assert_eq!(in_sub.len(), 1, "{in_sub:?}");
        assert_eq!(
            in_sub[0].project_root.as_deref(),
            Some(sub.to_string_lossy().as_ref()),
            "the row names the sub-project"
        );
        assert_eq!(
            count_rows(&main),
            0,
            "the main checkout's database took the row"
        );
        assert_eq!(
            count_rows(&wt),
            0,
            "the worktree root's database took the row"
        );
    }

    /// `usage.db` is a symbolic link to a database in another directory: SQLite uses the
    /// target's log (`<target>-wal`), so the door looks at that file, both for the sync mode of the
    /// next open and for its own checkpoint. A path built from the link's name would stat a log
    /// that does not exist, and the target's log would grow without bound.
    /// mutation: build the log path from the `usage.db` name beside the project instead of the
    /// connection's path.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_database_uses_the_targets_log() {
        let target_root = fixture();
        let project_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
        std::os::unix::fs::symlink(
            target_root.path().join(".codescout").join("usage.db"),
            project_dir.path().join(".codescout").join("usage.db"),
        )
        .unwrap();

        let bound = db::DOOR_WAL_CHECKPOINT_BYTES + 128 * 1024;
        let mut largest = 0;
        for i in 0..400 {
            assert!(call(project_dir.path(), None, Ok(json!({}))));
            let len = wal_len(target_root.path());
            largest = largest.max(len);
            assert!(
                len <= bound,
                "call {i}: the target's log is {len} bytes, bound {bound}"
            );
        }
        assert!(
            largest > db::DOOR_WAL_CHECKPOINT_BYTES / 2,
            "the log never grew ({largest} bytes): the test proves nothing"
        );
        assert!(
            !project_dir
                .path()
                .join(".codescout")
                .join("usage.db-wal")
                .exists(),
            "a log beside the link would be a second log"
        );
        assert!(wal_len(target_root.path()) > 0, "precondition: a live log");
        let conn = db::open_db_door(project_dir.path()).unwrap();
        let sync: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            sync, 1,
            "the target's live log makes the door sync a header"
        );
    }

    /// One delivery record of the `anchored-entries` engine, as `deliver_path` hands it back.
    fn anchored_delivery() -> crate::usage::deliveries::DeliveryRecord {
        crate::usage::deliveries::DeliveryRecord {
            engine: "anchored-entries",
            ledger_keys: vec!["anchored:notes/notes/e1".to_string()],
            blocks: vec![],
            hint: false,
            rearm: vec![],
        }
    }

    /// The columns of a native row that [`Row`] does not read: `(codescout_sha, codescout_dirty,
    /// agent_id, deliveries_json)` of the last row.
    fn native_columns(root: &Path) -> (Option<String>, i64, Option<String>, Option<String>) {
        let conn = Connection::open_with_flags(
            root.join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        conn.query_row(
            "SELECT codescout_sha, codescout_dirty, agent_id, deliveries_json \
             FROM tool_calls ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    }

    // mutation: record under `call:Read` or the bare tool name; drop the path, the principal, the
    // agent id, the deliveries or the build provenance.
    #[test]
    fn record_native_writes_the_native_row() {
        let dir = git_fixture();
        let wrote = record_native(
            dir.path(),
            "Read",
            "src/a.rs",
            "2026-12-08 10:00:00.000",
            12,
            "s1/agentA",
            Some("agentA"),
            &[anchored_delivery()],
        )
        .unwrap();
        assert!(wrote);
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        assert_eq!(r.tool_name, "native:Read");
        assert!(is_native_tool_name(&r.tool_name));
        assert!(!is_door_tool_name(&r.tool_name));
        assert_eq!(r.outcome, "success");
        assert_eq!(r.error_msg, None);
        let input: Value = serde_json::from_str(r.input_json.as_deref().unwrap()).unwrap();
        assert_eq!(input, json!({"path": "src/a.rs"}));
        assert_eq!(r.cc_session_id.as_deref(), Some("s1/agentA"));
        assert_eq!(
            r.project_root.as_deref(),
            Some(dir.path().to_string_lossy().as_ref())
        );
        assert_eq!(r.latency_ms, 12);
        assert_eq!(r.started_at.as_deref(), Some("2026-12-08 10:00:00.000"));
        assert_eq!(r.client_name.as_deref(), Some("native"));
        let (sha, dirty, agent_id, deliveries) = native_columns(dir.path());
        let build = db::BuildProvenance::current();
        assert_eq!(
            sha.as_deref(),
            Some(build.sha),
            "the build's sha, as a door row"
        );
        assert_eq!(dirty, i64::from(build.dirty), "the build's dirty bit");
        assert_eq!(agent_id.as_deref(), Some("agentA"));
        let deliveries = deliveries.expect("a native row always carries its deliveries");
        assert!(deliveries.contains("\"anchored-entries\""), "{deliveries}");
        assert_eq!(
            Some(deliveries),
            crate::usage::deliveries::to_column(&Some(vec![anchored_delivery()])),
            "serialized as the MCP recorder serializes it"
        );
    }

    // mutation: open the database with `open_db` (which creates it), or create `.codescout`.
    #[test]
    fn record_native_without_a_database_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let wrote = record_native(
            dir.path(),
            "Read",
            "src/a.rs",
            "2026-12-08 10:00:00.000",
            1,
            "s1",
            None,
            &[],
        )
        .unwrap();
        assert!(!wrote);
        assert!(!dir.path().join(".codescout").exists());
    }

    // mutation: store the bare session (`s1`) in `cc_session_id`, or leave `agent_id` empty for a
    // subagent, in the native row.
    #[tokio::test]
    async fn a_native_row_and_an_mcp_row_of_one_subagent_share_their_pair() {
        let dir = git_fixture();
        // The MCP server's recorder for the principal `s1/agentA`, filled as `src/server.rs` fills
        // it: the composed principal as the session, its agent half as the agent id.
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let recorder = super::super::UsageRecorder::new(
            agent,
            false,
            "mcp-session".to_string(),
            "s1/agentA".to_string(),
            Some("agentA".to_string()),
            None,
        );
        let _ = recorder
            .record_content("symbols", &json!({"path": "src/a.rs"}), None, || async {
                Ok(vec![rmcp::model::Content::text("ok")])
            })
            .await;
        assert!(record_native(
            dir.path(),
            "Edit",
            "src/a.rs",
            "2026-12-08 10:00:00.000",
            1,
            "s1/agentA",
            Some("agentA"),
            &[],
        )
        .unwrap());
        let conn = Connection::open_with_flags(
            dir.path().join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let pair = |tool: &str| -> (Option<String>, Option<String>) {
            conn.query_row(
                "SELECT cc_session_id, agent_id FROM tool_calls WHERE tool_name = ?1",
                [tool],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        let mcp = pair("symbols");
        assert_eq!(
            mcp,
            (Some("s1/agentA".to_string()), Some("agentA".to_string()))
        );
        assert_eq!(
            pair("native:Edit"),
            mcp,
            "one (cc_session_id, agent_id) pair"
        );
    }

    #[test]
    fn resolve_door_client_follows_the_five_tier_precedence_and_conflict_rules() {
        // Tier 1: CLI `--client` beats everything, including env client, caller, and harness vars.
        assert_eq!(
            resolve_door_client(
                Some(" cli-poller "),
                Some("env-poller"),
                Some("hook"),
                Some("1"),
                Some("agy-1"),
                None,
                Some("claude-1"),
                None,
            ),
            "cli-poller"
        );

        // Tier 2: `CODESCOUT_CLIENT` beats `CODESCOUT_CALLER` and harness vars.
        assert_eq!(
            resolve_door_client(
                None,
                Some("ext-consumer"),
                Some("hook"),
                None,
                None,
                None,
                Some("claude-1"),
                None,
            ),
            "ext-consumer"
        );

        // Malformed or empty `CODESCOUT_CLIENT` falls through without failing.
        for bad in ["", "   ", "two words", "bad\nline", &"x".repeat(65)] {
            assert_eq!(
                resolve_door_client(
                    None,
                    Some(bad),
                    None,
                    None,
                    None,
                    None,
                    Some("claude-1"),
                    None,
                ),
                "door:claude-code",
                "{bad:?}"
            );
        }

        // Tier 3: `CODESCOUT_CALLER` labels helper/hook runs even inside an agent harness shell.
        assert_eq!(
            resolve_door_client(
                None,
                None,
                Some("hook"),
                None,
                None,
                None,
                Some("claude-1"),
                None,
            ),
            "door:hook"
        );
        assert_eq!(
            resolve_door_client(
                None,
                None,
                Some("hook:hot-view"),
                None,
                None,
                None,
                Some("claude-1"),
                None,
            ),
            "door:hook:hot-view"
        );
        assert_eq!(
            resolve_door_client(
                None,
                None,
                Some("door:custom"),
                None,
                None,
                None,
                None,
                None
            ),
            "door:custom"
        );
        // A `CODESCOUT_CALLER` that names a reserved native harness cannot impersonate Tier 4, and
        // a 64-character caller keeps its `door:` prefix instead of masquerading as `CODESCOUT_CLIENT`.
        for reserved in ["claude-code", "door:claude-code", "codex", "agy"] {
            let got = resolve_door_client(None, None, Some(reserved), None, None, None, None, None);
            assert!(
                got.starts_with("door:caller:"),
                "{reserved} -> {got} must not collide with {HARNESS_DOOR_CLIENTS:?}"
            );
            assert!(!HARNESS_DOOR_CLIENTS.contains(&got.as_str()));
        }
        let long_caller = "h".repeat(64);
        let got_long =
            resolve_door_client(None, None, Some(&long_caller), None, None, None, None, None);
        assert!(got_long.starts_with("door:"), "{got_long}");
        assert_eq!(got_long.chars().count(), CLIENT_MAX);

        // Tier 4: Native agent harnesses (Agy outranks leftover Claude/Codex; unreadable Agy does
        // not fall back to leftover Claude; simultaneous Claude + Codex conflicts to "door").
        assert_eq!(
            resolve_door_client(
                None,
                None,
                None,
                Some("1"),
                Some("agy-root-1"),
                None,
                Some("leftover-claude"),
                None,
            ),
            "door:agy"
        );
        assert_eq!(
            resolve_door_client(
                None,
                None,
                None,
                Some("1"),
                Some("agy-child-1"),
                Some(r#"{"rootConversationId":"agy-root-2"}"#),
                Some("leftover-claude"),
                None,
            ),
            "door:agy"
        );
        assert_eq!(
            resolve_door_client(
                None,
                None,
                None,
                Some("1"),
                Some("agy-child-1"),
                Some("{}"),
                Some("leftover-claude"),
                None,
            ),
            "door"
        );
        assert_eq!(
            resolve_door_client(None, None, None, None, None, None, Some("claude-1"), None),
            "door:claude-code"
        );
        assert_eq!(
            resolve_door_client(None, None, None, None, None, None, None, Some("codex-1")),
            "door:codex"
        );
        assert_eq!(
            resolve_door_client(
                None,
                None,
                None,
                None,
                None,
                None,
                Some("claude-1"),
                Some("codex-1"),
            ),
            "door"
        );

        // Tier 5: Terminal user or unlabelled script outside any harness.
        assert_eq!(
            resolve_door_client(None, None, None, None, None, None, None, None),
            "door"
        );

        // `resolve_door_session_id` matches `resolve_door_client` across all native harnesses.
        assert_eq!(
            resolve_door_session_id(Some("1"), Some("agy-root-1"), None, Some("claude-1"), None)
                .as_deref(),
            Some("agy-root-1")
        );
        assert_eq!(
            resolve_door_session_id(
                Some("1"),
                Some("agy-sub"),
                Some("{}"),
                Some("claude-1"),
                None
            ),
            None
        );
        assert_eq!(
            resolve_door_session_id(None, None, None, Some("claude-1"), None).as_deref(),
            Some("claude-1")
        );
        assert_eq!(
            resolve_door_session_id(None, None, None, None, Some("codex-1")).as_deref(),
            Some("codex-1")
        );
        assert_eq!(
            resolve_door_session_id(None, None, None, Some("claude-1"), Some("codex-1")),
            None
        );
    }

    #[test]
    fn parse_door_client_accepts_plain_identifiers_and_rejects_invalid_ones() {
        for good in [
            "poller",
            "ci:nightly",
            "script_1.py",
            "team/bot-2",
            &"a".repeat(64),
        ] {
            assert_eq!(parse_door_client(good).as_deref(), Ok(good), "{good}");
        }
        assert_eq!(
            parse_door_client("  trimmed-name \n").as_deref(),
            Ok("trimmed-name")
        );
        for bad in ["", "   ", "has space", "bad$char", &"a".repeat(65)] {
            assert!(parse_door_client(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn record_call_and_run_with_client_store_the_explicit_client_label() {
        let dir = fixture();
        assert!(record_call_with_client(
            &project_at(dir.path()),
            "doc",
            &json!({"action": "find"}),
            "2026-12-24 10:00:00.000",
            4,
            None,
            &Ok(json!({"items": []})),
            Some(12),
            Some("ext-poller"),
        )
        .unwrap());
        assert!(record_run_with_client(
            dir.path(),
            "box",
            &json!({"key": null, "verb": "open", "args": []}),
            "2026-12-24 10:00:01.000",
            9,
            Some("sess-1"),
            &Ok(json!({"code": 0, "output_bytes": 42})),
            Some("door:claude-code"),
        )
        .unwrap());
        let recorded = rows(dir.path());
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0].client_name.as_deref(), Some("ext-poller"));
        assert_eq!(recorded[1].client_name.as_deref(), Some("door:claude-code"));
    }
}
