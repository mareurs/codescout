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
//! **Output contract.** One JSON value on stdout. Success prints the tool's result and exits 0; in a
//! Claude Code session (`CLAUDE_CODE_SESSION_ID` set) the first call of each shape also carries one
//! `_guide` key with the guide section an MCP call would receive (see [`attach_door_guide`]).
//! Failure exits 1 and prints `{"ok":false,"error":…}`; a recoverable error is rendered
//! by the MCP server's own renderer (`RecoverableError::to_body`), so it carries its guidance
//! (under `hint`, `warning` or `must_follow`) and every extra key, as an MCP caller sees them.
//! When stdout cannot take the answer (a full disk), the door says so on stderr and exits 1; a
//! reader that went away (`| head -0`) is not a failure. Tracing stays on stderr.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use serde_json::{json, Value};

use crate::cli::{open_ctx, read_at_or_stdin, write_lock, CommonOpts};
use crate::engines::coordinator::{Emitted, PostCtx};
use crate::engines::emitters::emit_guide_sections;
use crate::librarian::adapter::{
    bridge_recoverable_error, librarian_call_is_write, librarian_content_topic,
    librarian_param_aliases,
};
use crate::librarian::tools::{all_tools, ToolContext};
use crate::tools::action_selector_key;
use crate::tools::guide_ledger::GuideLedger;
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

    let cc_session_id = std::env::var("CLAUDE_CODE_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty());
    if let Some(project) = ctx.current_project.as_ref() {
        if let Err(e) = crate::usage::door::record_call(
            project,
            tool,
            &input,
            &started_at,
            latency_ms,
            cc_session_id.as_deref(),
            &result,
        ) {
            tracing::warn!("the usage record of this call was not written: {e:#}");
        }
    }
    // After the record, so the guide never changes what the usage row holds.
    let result = result.map(|mut answer| {
        attach_door_guide(
            &mut answer,
            tool,
            &input,
            cc_session_id.as_deref(),
            guide_hints_dir(),
        );
        answer
    });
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

/// Where the guide ledgers live: the directory the MCP server keeps its own in.
fn guide_hints_dir() -> Option<PathBuf> {
    crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("guide_hints"))
}

/// Adds the guide section an MCP call of the same shape would receive, as a `_guide` string on the
/// answer, the first time a Claude Code session makes such a call.
///
/// An MCP call gets its guide from the server (`_guide_hint` and a trailing block). The door has no
/// server, so without this a session that reaches `doc` only through `codescout call` would never
/// see a rule (direction entry `ca4252690040e892`, point 2).
///
/// What it does, and what it leaves alone:
/// - It reuses the MCP path: [`emit_guide_sections`] with the same selector (`doc.<action>`) and the
///   same content topic ([`librarian_content_topic`]), so the sections and their byte budgets are the
///   server's.
/// - "First time" is a per-session ledger of its own, `door-<session id>` under the server's
///   `guide_hints` directory. It is not the server's file: the ledger assumes one writer per file
///   (`GuideLedger::persist`), and the server rewrites its whole file. A guide that the MCP side
///   already served is sent once more through the door; the other direction never suppresses one.
/// - With no session id there is no ledger, so nothing is added. A shell script, a CI job and a
///   `codescout py` script keep today's answer byte for byte, and no call stamps a guide that nobody
///   read.
/// - Only an object answer gets the key. An error answer already carries its own `hint`.
pub(crate) fn attach_door_guide(
    answer: &mut Value,
    tool: &str,
    input: &Value,
    session: Option<&str>,
    dir: Option<PathBuf>,
) {
    let Some(session) = session.filter(|s| !s.is_empty()) else {
        return;
    };
    if !answer.is_object() {
        return;
    }
    let selector = action_selector_key(tool, input);
    let mut ledger = GuideLedger::load(&format!("door-{session}"), dir);
    let text = {
        let ctx = PostCtx {
            selector: selector.as_deref(),
            value: answer,
            content_topic: Some(librarian_content_topic(answer)),
            overflowing: false,
        };
        match emit_guide_sections(&ctx, &mut ledger) {
            Emitted::Claimed(emission) => emission
                .blocks
                .iter()
                .filter_map(|block| block.as_text().map(|t| t.text.as_str()))
                .collect::<Vec<_>>()
                .join("\n"),
            Emitted::Declined => String::new(),
        }
    };
    if !text.is_empty() {
        answer["_guide"] = Value::String(text);
    }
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
#[cfg(test)]
mod guide_tests {
    use super::*;

    fn find() -> Value {
        json!({"action": "find"})
    }

    fn append() -> Value {
        json!({"action": "append_entry", "id": "0123456789abcdef", "id_prefix": "T"})
    }

    /// A `find` answer that names no tracker path, so it routes to the `librarian` topic.
    fn answer() -> Value {
        json!({"count": 0, "items": []})
    }

    fn guide(a: &Value) -> Option<&str> {
        a.get("_guide").and_then(Value::as_str)
    }

    fn hints() -> (tempfile::TempDir, Option<PathBuf>) {
        let dir = tempfile::tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        (dir, Some(hints))
    }

    #[test]
    fn the_first_call_of_a_shape_carries_the_guide_and_the_second_does_not() {
        let (_dir, hints) = hints();
        let mut first = answer();
        attach_door_guide(&mut first, "doc", &find(), Some("sess-1"), hints.clone());
        let text = guide(&first).expect("the first call of the shape carries a guide");
        assert!(!text.trim().is_empty(), "{first}");
        assert_eq!(first["count"], json!(0), "the result is still there");

        let mut again = answer();
        attach_door_guide(&mut again, "doc", &find(), Some("sess-1"), hints);
        assert_eq!(again, answer(), "the same shape twice adds nothing");
    }

    #[test]
    fn a_different_shape_in_the_same_session_gets_its_own_section() {
        let (_dir, hints) = hints();
        let mut a = answer();
        attach_door_guide(&mut a, "doc", &find(), Some("sess-1"), hints.clone());
        let mut b = json!({"id": "0123456789abcdef"});
        attach_door_guide(&mut b, "doc", &append(), Some("sess-1"), hints);
        let (a, b) = (guide(&a).expect("find"), guide(&b).expect("append_entry"));
        assert_ne!(a, b, "each shape ships the section written for it");
    }

    #[test]
    fn a_call_without_a_session_id_is_not_changed_and_writes_no_ledger() {
        for session in [None, Some("")] {
            let (dir, hints) = hints();
            let mut a = answer();
            attach_door_guide(&mut a, "doc", &find(), session, hints);
            assert_eq!(a, answer(), "session {session:?}");
            assert!(
                !dir.path().join("guide_hints").exists(),
                "no session, no ledger file, session {session:?}"
            );
        }
    }

    #[test]
    fn another_session_is_served_the_guide_again() {
        let (_dir, hints) = hints();
        let mut one = answer();
        attach_door_guide(&mut one, "doc", &find(), Some("sess-1"), hints.clone());
        let mut two = answer();
        attach_door_guide(&mut two, "doc", &find(), Some("sess-2"), hints);
        assert!(guide(&one).is_some() && guide(&two).is_some());
        assert_eq!(guide(&one), guide(&two));
    }

    #[test]
    fn the_door_keeps_its_own_ledger_file_beside_the_servers() {
        let (dir, hints) = hints();
        let mut a = answer();
        attach_door_guide(&mut a, "doc", &find(), Some("sess-1"), hints);
        let names: Vec<String> = std::fs::read_dir(dir.path().join("guide_hints"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            ["door-sess-1.json"],
            "the server's own is sess-1.json"
        );
    }

    #[test]
    fn an_answer_that_is_not_an_object_is_left_alone() {
        let (_dir, hints) = hints();
        let mut a = json!(["x"]);
        attach_door_guide(&mut a, "doc", &find(), Some("sess-1"), hints);
        assert_eq!(a, json!(["x"]));
    }
}
