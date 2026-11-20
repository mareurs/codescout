//! `codescout call <tool> '<json>'` — the generic door onto an MCP librarian tool.
//!
//! The door runs the MCP tool's own `call` on the context [`open_ctx`] builds, so a caller outside
//! an MCP session (a shell script, a Python script) gets every action of the tool with the guards
//! that live in the tool: `refuse_dry_run`, the `doc.<action>` audit-verb stamp, the argument
//! validation. It adds only what a one-shot process needs around the tool: the parameter aliases
//! the MCP dispatcher applies, and the project write lock for a call the server would also treat
//! as a write.
//!
//! It does NOT run `guard_worktree_write` (`LibrarianAdapter::call`): that guard reads the
//! server's agent state, which a CLI process does not have.
//!
//! **Output contract.** One JSON value on stdout. Success prints the tool's result unchanged and
//! exits 0. Failure exits 1 and prints `{"ok":false,"error":…}`; a recoverable error is rendered
//! by the MCP server's own renderer (`RecoverableError::to_body`), so it carries its guidance
//! (under `hint`, `warning` or `must_follow`) and every extra key, as an MCP caller sees them.
//! When stdout cannot take the answer (a full disk), the door says so on stderr and exits 1; a
//! reader that went away (`| head -0`) is not a failure. Tracing stays on stderr.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use serde_json::{json, Value};

use crate::cli::{open_ctx, read_at_or_stdin, write_lock, CommonOpts};
use crate::librarian::adapter::{
    bridge_recoverable_error, librarian_call_is_write, librarian_param_aliases,
};
use crate::librarian::tools::{all_tools, ToolContext};
use crate::tools::param_alias::normalize_params;

/// The tools the door runs. Another tool joins by one more name, after someone has checked that it
/// runs on the context [`open_ctx`] builds.
pub const CALLABLE_TOOLS: &[&str] = &["doc"];

/// Arguments of `codescout call`.
#[derive(Debug, Args)]
pub struct CallArgs {
    /// The tool to call. Callable: `doc`.
    pub tool: String,
    /// The tool's argument object, as the MCP tool takes it: a JSON object, `@<file>` to read it
    /// from a file, or `-` to read it from stdin.
    pub input: Option<String>,
    /// Print the tool's input schema (a JSON object) and exit 0. Needs no project.
    #[arg(long)]
    pub schema: bool,
    /// Optional project root override (defaults to cwd).
    #[arg(long)]
    pub project: Option<PathBuf>,
}

/// What the door prints and the exit code it ends with.
pub(crate) struct Outcome {
    pub code: i32,
    pub stdout: String,
}

fn failure(error: impl Into<String>, hint: Option<String>) -> Outcome {
    let mut v = json!({"ok": false, "error": error.into()});
    if let Some(h) = hint {
        v["hint"] = Value::String(h);
    }
    Outcome {
        code: 1,
        stdout: v.to_string(),
    }
}

/// `anyhow` error to a failure outcome. A recoverable error is bridged to the host type and
/// rendered by `RecoverableError::to_body`, the renderer the MCP server uses, so a script sees the
/// same fields (`hint`, `warning` or `must_follow`, and every `extra` key such as
/// `scoped_miss_tier`) that an MCP caller sees. Any other error is `{"ok":false,"error":…}`.
fn failure_of(e: anyhow::Error) -> Outcome {
    let e = bridge_recoverable_error(e);
    match e.downcast_ref::<crate::tools::RecoverableError>() {
        Some(r) => Outcome {
            code: 1,
            stdout: r.to_body().to_string(),
        },
        None => failure(format!("{e:#}"), None),
    }
}

/// The refusal for a tool the door does not run, or `None` when it runs it.
fn refuse_uncallable(tool: &str) -> Option<Outcome> {
    if CALLABLE_TOOLS.contains(&tool) {
        return None;
    }
    Some(failure(
        format!(
            "`{tool}` is not callable through `codescout call`; callable tools: {}",
            CALLABLE_TOOLS.join(", ")
        ),
        None,
    ))
}

/// Run `tool` with `raw_input` on `ctx`. Stops at the first failure, in this order: the tool is
/// not callable, the input is not a JSON object, the input carries `workspace`, the write lock is
/// refused, the tool errs.
pub(crate) async fn call_tool(ctx: &ToolContext, tool: &str, raw_input: &str) -> Outcome {
    if let Some(refusal) = refuse_uncallable(tool) {
        return refusal;
    }
    let mut input: Value = match serde_json::from_str(raw_input) {
        Ok(v) => v,
        Err(e) => return failure(format!("the input is not valid JSON: {e}"), None),
    };
    if !input.is_object() {
        return failure(
            "the input must be a JSON object (the tool's argument object)",
            Some(
                "for example: codescout call doc '{\"action\":\"find\",\"kind\":\"spec\"}'".into(),
            ),
        );
    }
    // The MCP server resolves a `workspace` pin and fails loudly when it cannot; the door has one
    // project, so it refuses the key rather than answer from another project in silence.
    if input.get("workspace").is_some() {
        return failure(
            "`workspace` is not an argument of `codescout call`: the door runs against one \
             project and does not resolve a workspace pin",
            Some("drop `workspace` and name the project with `--project <dir>`".into()),
        );
    }
    let Some(inner) = all_tools().into_iter().find(|t| t.name() == tool) else {
        return failure(format!("`{tool}` is not a registered tool"), None);
    };
    normalize_params(&mut input, librarian_param_aliases(tool));

    // From here the call reaches the tool: a refusal at the lock is a failed call and is recorded
    // with it. The recording sits after the tool returns and before the answer is built, so it
    // never changes what is printed (a failure of its own goes to stderr).
    let started_at = crate::usage::db::now_timestamp();
    let timer = std::time::Instant::now();
    let result = run_tool(ctx, tool, &*inner, input.clone()).await;
    let latency_ms = i64::try_from(timer.elapsed().as_millis()).unwrap_or(i64::MAX);

    if let Some(project) = ctx.current_project.as_ref() {
        let cc_session_id = std::env::var("CLAUDE_CODE_SESSION_ID").ok();
        if let Err(e) = crate::usage::door::record_call(
            project,
            tool,
            &input,
            &started_at,
            latency_ms,
            cc_session_id.as_deref().filter(|s| !s.is_empty()),
            &result,
        ) {
            tracing::warn!("the usage record of this call was not written: {e:#}");
        }
    }
    outcome_of_result(result)
}

/// The write lock for a call the server would also treat as a write (held until the tool body
/// returns; a read takes none), then the tool's own `call`.
async fn run_tool(
    ctx: &ToolContext,
    tool: &str,
    inner: &dyn crate::librarian::tools::Tool,
    input: Value,
) -> anyhow::Result<Value> {
    let _lock = if librarian_call_is_write(tool, &input) {
        let action = input.get("action").and_then(Value::as_str).unwrap_or("");
        Some(write_lock::take(ctx, &format!("call {tool}.{action}")).await?)
    } else {
        None
    };
    inner.call(ctx, input).await
}

/// The door's answer for a finished call: the tool's value on stdout for `Ok`, the failure body
/// [`failure_of`] renders for `Err`.
fn outcome_of_result(result: anyhow::Result<Value>) -> Outcome {
    match result {
        Ok(v) => Outcome {
            code: 0,
            stdout: v.to_string(),
        },
        Err(e) => failure_of(e),
    }
}

/// The input schema of `tool`, or the refusal.
fn schema_outcome(tool: &str) -> Outcome {
    if let Some(refusal) = refuse_uncallable(tool) {
        return refusal;
    }
    match all_tools().into_iter().find(|t| t.name() == tool) {
        Some(t) => Outcome {
            code: 0,
            stdout: t.input_schema().to_string(),
        },
        None => failure(format!("`{tool}` is not a registered tool"), None),
    }
}

async fn outcome_of(args: &CallArgs) -> Outcome {
    if args.schema {
        return schema_outcome(&args.tool);
    }
    if let Some(refusal) = refuse_uncallable(&args.tool) {
        return refusal;
    }
    let Some(raw) = args.input.as_deref() else {
        return failure(
            "no input: pass a JSON object, `@<file>` or `-` (stdin)",
            Some(format!(
                "codescout call {} '<json object>'; `--schema` prints the arguments",
                args.tool
            )),
        );
    };
    let raw = match read_at_or_stdin(raw) {
        Ok(s) => s,
        Err(e) => return failure(format!("{e:#}"), None),
    };
    let opts = CommonOpts {
        project: args.project.clone(),
        json: true,
        no_color: true,
    };
    let ctx = match open_ctx(&opts).await {
        Ok(c) => c,
        Err(e) => return failure_of(e),
    };
    call_tool(&ctx, &args.tool, &raw).await
}

/// Write the door's answer and flush it. `Ok` when the reader has gone away (`BrokenPipe`, as in
/// `codescout call doc ... | head -0`: the call has already done its work); any other error is
/// returned.
fn write_answer(out: &mut impl std::io::Write, answer: &str) -> std::io::Result<()> {
    match writeln!(out, "{answer}").and_then(|()| out.flush()) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

/// Print the outcome and exit with its code when it is not `0`.
///
/// The answer is the whole job of the door, so a write that fails is a failure of the call: with
/// `> answer.json` on a full disk the file would be empty or cut behind an exit `0`. Stdout cannot
/// take the error, so it goes to stderr, and the exit code is `1`, or the call's own code when that
/// is not `0`. A reader that went away is not a failure (see [`write_answer`]).
pub async fn run(args: CallArgs) -> Result<()> {
    use std::io::Write;

    let out = outcome_of(&args).await;
    let written = write_answer(&mut std::io::stdout(), &out.stdout);
    if let Err(e) = &written {
        // A stderr that hung up loses the message too: `eprintln!` would panic on it.
        let _ = writeln!(std::io::stderr(), "codescout call: writing to stdout: {e}");
    }
    let code = match (out.code, &written) {
        (0, Err(_)) => 1,
        (code, _) => code,
    };
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}
