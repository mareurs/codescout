//! `codescout call <tool> '<json>'` — the generic door onto an MCP librarian tool, and onto the
//! server's semantic search.
//!
//! The door runs the MCP tool's own `call` on the context [`open_ctx`] builds, so a caller outside
//! an MCP session (a shell script, a Python script) gets every action of the tool with the guards
//! that live in the tool: `refuse_dry_run` and the argument validation. It adds only what a
//! one-shot process needs around the tool: the parameter aliases
//! the MCP dispatcher applies, and the project write lock for a call the server would also treat
//! as a write.
//!
//! A second family, [`SERVER_CALLABLE`], holds the server's own read tools. They run on
//! `cli::tool_ctx` (the cheap context when the input names no `project_id`), print the tool's
//! whole result with no `@tool_*` handle, and write one `call:<tool>` row.
//!
//! It runs no server-side session state: a CLI process has no agent state to read.
//!
//! **Output contract.** One JSON value on stdout. Success prints the tool's result and exits 0; in a
//! Claude Code or agy session the first call of each shape also carries one
//! `_guide` key with the guide section an MCP call would receive (see [`attach_door_guide`]).
//! Failure exits 1 and prints `{"ok":false,"error":…}`; a recoverable error is rendered
//! by the MCP server's own renderer (`RecoverableError::to_body`), so it carries its guidance
//! (under `hint`, `warning` or `must_follow`) and every extra key, as an MCP caller sees them.
//! When stdout cannot take the answer (a full disk), the door says so on stderr and exits 1; a
//! reader that went away (`| head -0`) is not a failure. Tracing stays on stderr.
//!
//! **Text fields.** `--text <field> <source>` (repeatable) fills a string field of the input raw,
//! from stdin (`-`) or a file, so the text never passes through JSON escaping; the input holds
//! the rest. Before that, the door refuses an input whose strings hold a control character that an
//! escape decoded to (a `\t` from `C:\temp` written by hand); `--encoded` declares that an encoder
//! (`jq`, `json.dumps`) wrote the input and skips that check. The grammar and the guard are in
//! `text_fields`. A refusal of the input stage (invalid JSON, the guard, a source that cannot be
//! read, a pointer that misses, a field given twice, two names of one field) is a failed call like
//! any other: it prints `{"ok":false,"error":…}` and leaves a `call:doc` row. The guard always
//! carries the `--text` form under `hint`, and so does a parse error at a backslash; the other
//! refusals carry no `hint`. The row's input is the effective input plus a reserved
//! `_door` key (`{"text":[pointers],"encoded":bool}`, absent when neither flag was used and no
//! verb made the call; a verb call (`codescout doc get|find|create|update`) always carries it, with
//! `"via":"doc-verb"` added; on a
//! refusal `text` lists every requested field); an
//! input that is not JSON is recorded as `{"_door":{"unparsed":"<first 2000 characters>"}}`.

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Args;
use serde_json::{json, Value};

use crate::cli::text_fields::{
    apply_text, check_stdin_use, field_pointer, find_control_escape, guard_refusal,
    parse_error_hint, read_text, TextArg,
};
use crate::cli::{open_ctx, read_at_or_stdin, write_lock, CommonOpts};
use crate::engines::coordinator::{Emitted, PostCtx};
use crate::engines::emitters::emit_guide_sections;
use crate::librarian::adapter::{
    bridge_recoverable_error, librarian_call_is_write, librarian_call_takes_write_lock,
};
use crate::librarian::tools::{all_tools, ToolContext};
use crate::tools::action_selector_key;
use crate::tools::guide_ledger::GuideLedger;
use crate::tools::librarian_adapter::{librarian_content_topic, librarian_param_aliases};
use crate::tools::param_alias::normalize_params;

/// The tools the door runs. Another tool joins by one more name, after someone has checked that it
/// runs on the context [`open_ctx`] builds.
pub const CALLABLE_TOOLS: &[&str] = &["doc", "librarian"];

/// The server's own tools that the door runs, on the server's context (`cli::tool_ctx::server_tool_ctx`)
/// and with the tool's `call` itself. A name joins after someone has checked that the tool runs on
/// that context and needs no service of the server's dispatcher. Only read tools join: the write
/// gate lives in the dispatcher, which the door does not use.
pub const SERVER_CALLABLE: &[&str] = &["search_by_description"];

/// The server tool the door runs under `tool`, or `None`. The server keeps its tool list inline, so
/// each name of [`SERVER_CALLABLE`] has its arm here.
fn server_tool(tool: &str) -> Option<std::sync::Arc<dyn crate::tools::Tool>> {
    match tool {
        "search_by_description" => {
            Some(std::sync::Arc::new(crate::tools::semantic::SemanticSearch))
        }
        _ => None,
    }
}

/// Whether the door runs `tool`, of either family.
fn is_callable(tool: &str) -> bool {
    CALLABLE_TOOLS.contains(&tool) || SERVER_CALLABLE.contains(&tool)
}

/// Arguments of `codescout call`.
#[derive(Debug, Args)]
pub struct CallArgs {
    /// The tool to call. Callable: `doc`, `librarian`, `search_by_description`.
    pub tool: String,
    /// The tool's argument object, as the MCP tool takes it: a JSON object, `@<file>` to read it
    /// from a file, or `-` to read it from stdin. A markdown field goes after it, raw, with `--text`.
    pub input: Option<String>,
    /// Read only after the input `help`: the action to explain, as in `codescout call doc help
    /// create`.
    pub topic: Option<String>,
    /// Print the tool's input schema (a JSON object) and exit 0. Needs no project.
    #[arg(long)]
    pub schema: bool,
    /// Optional project root override (defaults to cwd).
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Fill a string field raw from SOURCE (`-` = stdin, or a file), with no JSON escaping. FIELD
    /// is a key (`body`) or a JSON Pointer (`/patch/body_edits/0/content`). Repeatable.
    ///
    /// A top-level field from stdin: codescout call doc '{"action":"create","kind":"…","title":"…","rel_path":"docs/…"}' --text body - <<'EOF'
    ///
    /// A `body_edits` item from a file: codescout call doc '{"action":"update","id":"…","patch":{"body_edits":[{"heading":"## A","action":"replace"}]}}' --text /patch/body_edits/0/content f.md
    ///
    /// A whole body overwritten: codescout call doc '{"action":"update","id":"…","patch":{}}' --text /patch/body - <<'EOF'
    #[arg(
        long = "text",
        num_args = 2,
        value_names = ["FIELD", "SOURCE"],
        action = clap::ArgAction::Append
    )]
    pub text: Vec<String>,
    /// The input was produced by a JSON encoder (jq, json.dumps), not written by hand: skip the
    /// check for control characters decoded from escapes.
    #[arg(long)]
    pub encoded: bool,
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
    match e.downcast_ref::<crate::error::RecoverableError>() {
        Some(r) => Outcome {
            code: 1,
            stdout: r.to_body().to_string(),
        },
        None => failure(format!("{e:#}"), None),
    }
}

/// The refusal for a tool the door does not run, or `None` when it runs it.
fn refuse_uncallable(tool: &str) -> Option<Outcome> {
    if is_callable(tool) {
        return None;
    }
    Some(failure(
        format!(
            "`{tool}` is not callable through `codescout call`; callable tools: {}",
            CALLABLE_TOOLS
                .iter()
                .chain(SERVER_CALLABLE)
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        ),
        None,
    ))
}

/// Characters of an unparseable input that its usage row keeps.
const UNPARSED_CHARS: usize = 2000;

/// The usage row of one door call. The timer and the start stamp are taken when the call begins,
/// so a failure in the input stage is timed like a tool result, and every outcome from the parse
/// onward goes through [`crate::usage::door::record_call`] the same way: a refusal is an `Err`
/// result, the tool is not run.
struct CallRecord<'a> {
    /// The project whose `usage.db` takes the row. `None` writes no row.
    project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>,
    tool: &'a str,
    started_at: String,
    timer: std::time::Instant,
    /// Session id for guide/teach ledger injection (Claude Code or agy; never Codex so Codex CLI
    /// stdout stays unchanged).
    guide_session_id: Option<String>,
    /// Session id written to `tool_calls.cc_session_id` (Claude Code, Codex, or agy, matching
    /// `codescout box` and `door_client_from_env`).
    usage_session_id: Option<String>,
    /// Where the door's guide ledger lives. The process's own ([`guide_hints_dir`]) unless a test
    /// names another.
    hints_dir: Option<PathBuf>,
    client_name: String,
}

impl<'a> CallRecord<'a> {
    fn start(ctx: &'a ToolContext, tool: &'a str) -> Self {
        Self::for_project(ctx.current_project.clone(), tool)
    }

    /// The record of a call on `project`, which a context other than the librarian's may name: the
    /// session id comes from the process's environment and the ledger from [`guide_hints_dir`].
    fn for_project(
        project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>,
        tool: &'a str,
    ) -> Self {
        Self::build(
            project,
            tool,
            crate::session_key::harness_session_id(),
            crate::usage::door::door_session_id_from_env(),
            guide_hints_dir(),
            crate::usage::door::door_client_from_env(),
        )
    }

    fn build(
        project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>,
        tool: &'a str,
        guide_session_id: Option<String>,
        usage_session_id: Option<String>,
        hints_dir: Option<PathBuf>,
        client_name: String,
    ) -> Self {
        Self {
            project,
            tool,
            started_at: crate::usage::db::now_timestamp(),
            timer: std::time::Instant::now(),
            guide_session_id,
            usage_session_id,
            hints_dir,
            client_name,
        }
    }

    /// The milliseconds since the call started.
    fn elapsed_ms(&self) -> i64 {
        i64::try_from(self.timer.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    /// Write the row. A failure to write goes to stderr and never changes what is printed.
    fn write(&self, input: &Value, result: &anyhow::Result<Value>) {
        self.write_after(input, result, self.elapsed_ms());
    }

    /// [`CallRecord::write`] with the latency given, for a caller that adds to the answer after
    /// the tool returned. `output_bytes` is the length of the answer the door prints for `Ok`
    /// (`Value::to_string`, the text of [`outcome_of_result`]); an error records none, as the
    /// box door does.
    fn write_after(&self, input: &Value, result: &anyhow::Result<Value>, latency_ms: i64) {
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let output_bytes = result
            .as_ref()
            .ok()
            .and_then(|answer| i64::try_from(answer.to_string().len()).ok());
        if let Err(e) = crate::usage::door::record_call_with_client(
            project,
            self.tool,
            input,
            &self.started_at,
            latency_ms,
            self.usage_session_id.as_deref(),
            result,
            output_bytes,
            Some(&self.client_name),
        ) {
            tracing::warn!("the usage record of this call was not written: {e:#}");
        }
    }

    /// Record a refusal of the input as a failed call and return what the door prints for it.
    fn refuse(&self, input: &Value, error: String, hint: Option<String>) -> Outcome {
        let refusal = match &hint {
            Some(h) => crate::error::RecoverableError::with_hint(error.clone(), h.clone()),
            None => crate::error::RecoverableError::new(error.clone()),
        };
        self.write(input, &Err(refusal.into()));
        failure(error, hint)
    }
}

/// The input as its usage row keeps it: the effective input, and under the reserved top-level key
/// `_door` the fields that came from `--text` (as JSON Pointers), whether `--encoded` was given and,
/// when a verb made the call, `via` (the form that made it, so a count can tell it from the door's
/// JSON form). A call that used none of these has no `_door`. A reserved key, not a column: the lean
/// INSERT of `record_call` fails on a schema it does not match, so a new column would cost a migration.
fn annotated(input: &Value, text: &[String], encoded: bool, via: Option<&str>) -> Value {
    let mut recorded = input.clone();
    if !text.is_empty() || encoded || via.is_some() {
        if let Some(object) = recorded.as_object_mut() {
            let mut door = json!({"text": text, "encoded": encoded});
            if let Some(via) = via {
                door["via"] = json!(via);
            }
            object.insert("_door".into(), door);
        }
    }
    recorded
}

/// Read every `--text` source and put its text at its field, pushing each filled pointer onto
/// `filled`. A field named twice is refused before any source is read, naming both sources.
fn fill_text_fields(
    input: &mut Value,
    texts: &[TextArg],
    stdin: &mut dyn std::io::Read,
    filled: &mut Vec<String>,
) -> Result<(), String> {
    let mut seen: Vec<(String, &TextArg)> = Vec::new();
    for text in texts {
        let pointer = field_pointer(&text.field)?;
        if let Some((_, earlier)) = seen.iter().find(|(p, _)| *p == pointer) {
            return Err(format!(
                "`--text {} {}` and `--text {} {}` both fill `{pointer}`. Give the text once.",
                earlier.field, earlier.source, text.field, text.source
            ));
        }
        seen.push((pointer, text));
    }
    for text in texts {
        let body = read_text(text, stdin)?;
        filled.push(apply_text(input, &text.field, body, &text.source)?);
    }
    Ok(())
}

/// The refusal for a field that two keys name (`aliases` maps each alias to its canonical key)
/// when one of them was filled by `--text`: `normalize_params` would keep one value and drop the
/// other in silence. Only a top-level key can be an alias.
fn alias_collision(
    aliases: crate::tools::param_alias::AliasMap,
    input: &Value,
    filled: &[String],
) -> Option<String> {
    let object = input.as_object()?;
    for pointer in filled {
        let Some(key) = pointer.strip_prefix('/').filter(|k| !k.contains('/')) else {
            continue;
        };
        let canonical = aliases
            .iter()
            .find(|(alias, _)| *alias == key)
            .map_or(key, |(_, canonical)| *canonical);
        let rival = std::iter::once(canonical)
            .chain(
                aliases
                    .iter()
                    .filter(|(_, c)| *c == canonical)
                    .map(|(alias, _)| *alias),
            )
            .find(|name| *name != key && object.contains_key(*name));
        if let Some(rival) = rival {
            return Some(format!(
                "`--text {key}` fills `{key}`, and the input also holds `{rival}`: they are two \
                 names of the field `{canonical}`, and the call would keep one and drop the other. \
                 Give the text once."
            ));
        }
    }
    None
}

/// Run `tool` with `raw_input` on `ctx`. Stops at the first failure, in this order: the tool is
/// not callable, the input is not valid JSON, the input is not a JSON object, the input holds a
/// control character decoded from an escape (unless `encoded`), the `--text` arguments are refused
/// (a field twice, a source that cannot be read, a pointer that misses, a second source for a
/// field, two names of one field), the input carries `workspace`, the write lock is refused, the
/// tool errs.
///
/// `texts` are the `--text <field> <source>` pairs: each source is read whole (`stdin` serves `-`)
/// and put at its field after the control-character guard has looked at the input, so a TAB that
/// the source holds is never refused, and before the aliases, so `--text query -` reaches
/// `semantic` like an inline `query`.
///
/// Every failure from the parse onward but the "not an object", "not a registered tool" and
/// `workspace` refusals is
/// recorded like a tool result (see [`CallRecord`]).
pub(crate) async fn call_tool(
    ctx: &ToolContext,
    tool: &str,
    raw_input: &str,
    texts: &[TextArg],
    encoded: bool,
    stdin: &mut dyn std::io::Read,
) -> Outcome {
    let record = CallRecord::start(ctx, tool);
    if let Some(refusal) = refuse_uncallable(tool) {
        return refusal;
    }
    let (input, filled) = match prepare_input(
        &record,
        tool,
        raw_input,
        texts,
        encoded,
        stdin,
        librarian_param_aliases(tool),
    ) {
        Ok(prepared) => prepared,
        Err(answer) => return answer,
    };
    let Some(inner) = registered_tool(tool) else {
        return failure(format!("`{tool}` is not a registered tool"), None);
    };
    let result = run_recorded_tail(
        ctx, &record, tool, &*inner, input, &filled, encoded, None, false,
    )
    .await;
    outcome_of_result(result)
}

/// A `doc` call of a command that holds the project write lock already ([`write_lock::take`]), so
/// several calls and what stands between them are one step for every other writer. It leaves the usage
/// row of [`call_tool`].
pub(crate) async fn call_doc_under_lock(ctx: &ToolContext, input: Value) -> Outcome {
    let record = CallRecord::start(ctx, "doc");
    let Some(inner) = registered_tool("doc") else {
        return failure("`doc` is not a registered tool", None);
    };
    outcome_of_result(
        run_recorded_tail(ctx, &record, "doc", &*inner, input, &[], false, None, true).await,
    )
}

/// The input stages of a door call, shared by every family of tools: the JSON parse, the object
/// check, the `help` action, the control-character guard (unless `encoded`), the `--text` fields,
/// the collision of an alias with its canonical name (`aliases` are the tool's own), and the
/// refusal of a `workspace` key.
///
/// `Ok` is the input object and the pointers of the fields `--text` filled. `Err` is the answer the
/// door prints now: a refusal (recorded, except the not-an-object and `workspace` refusals) or the
/// `help` text.
fn prepare_input(
    record: &CallRecord<'_>,
    tool: &str,
    raw_input: &str,
    texts: &[TextArg],
    encoded: bool,
    stdin: &mut dyn std::io::Read,
    aliases: crate::tools::param_alias::AliasMap,
) -> Result<(Value, Vec<String>), Outcome> {
    let mut input: Value = match serde_json::from_str(raw_input) {
        Ok(v) => v,
        Err(e) => {
            let unparsed: String = raw_input.chars().take(UNPARSED_CHARS).collect();
            let unparsed = json!({"_door": {"unparsed": unparsed}});
            return Err(record.refuse(
                &unparsed,
                format!("the input is not valid JSON: {e}"),
                parse_error_hint(tool, raw_input, &e),
            ));
        }
    };
    if !input.is_object() {
        return Err(failure(
            "the input must be a JSON object (the tool's argument object)",
            Some(
                "for example: codescout call doc '{\"action\":\"find\",\"kind\":\"spec\"}'".into(),
            ),
        ));
    }
    if let Some(answer) = json_help(tool, &input) {
        return Err(answer);
    }
    // What a refused row records under `_door.text`: every field the call asked for, as a pointer
    // (the raw string when it is not a valid field), whether or not its source was reached.
    let requested: Vec<String> = texts
        .iter()
        .map(|t| field_pointer(&t.field).unwrap_or_else(|_| t.field.clone()))
        .collect();
    if !encoded {
        if let Some(hit) = find_control_escape(&input) {
            let (error, hint) = guard_refusal(tool, &hit);
            return Err(record.refuse(
                &annotated(&input, &requested, encoded, None),
                error,
                Some(hint),
            ));
        }
    }
    let mut filled: Vec<String> = Vec::new();
    if let Err(error) = fill_text_fields(&mut input, texts, stdin, &mut filled) {
        return Err(record.refuse(&annotated(&input, &requested, encoded, None), error, None));
    }
    if let Some(error) = alias_collision(aliases, &input, &filled) {
        return Err(record.refuse(&annotated(&input, &requested, encoded, None), error, None));
    }
    // The MCP server resolves a `workspace` pin and fails loudly when it cannot; the door has one
    // project, so it refuses the key rather than answer from another project in silence.
    if input.get("workspace").is_some() {
        return Err(failure(
            "`workspace` is not an argument of `codescout call`: the door runs against one \
             project and does not resolve a workspace pin",
            Some("drop `workspace` and name the project with `--project <dir>`".into()),
        ));
    }
    Ok((input, filled))
}

/// A server call whose input stages have run: the record (started now, so its latency covers the
/// context build that follows), the tool's argument object and the fields `--text` filled.
struct PreparedServerCall<'a> {
    record: CallRecord<'a>,
    input: Value,
    filled: Vec<String>,
    encoded: bool,
}

/// The input stages of [`prepare_input`] for a server `tool`. A refusal here is the door's answer;
/// it comes before any context is built, so a malformed input costs no `Agent` and no walk.
fn prepare_server_call<'a>(
    tool: &'a dyn crate::tools::Tool,
    project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>,
    raw_input: &str,
    texts: &[TextArg],
    encoded: bool,
    stdin: &mut dyn std::io::Read,
) -> Result<PreparedServerCall<'a>, Outcome> {
    let name = tool.name();
    let record = CallRecord::for_project(project, name);
    let (input, filled) = prepare_input(
        &record,
        name,
        raw_input,
        texts,
        encoded,
        stdin,
        tool.param_aliases(),
    )?;
    Ok(PreparedServerCall {
        record,
        input,
        filled,
        encoded,
    })
}

/// Run a prepared server call on `ctx`: the tool's own aliases, the notice for an argument the tool
/// does not have (the dispatcher's `advisory`, in the answer or in the refusal), the tool's `call`
/// itself, one usage row, and the answer as the tool returned it.
async fn run_server_call(
    tool: &dyn crate::tools::Tool,
    ctx: &crate::tools::ToolContext,
    call: PreparedServerCall<'_>,
) -> Outcome {
    let PreparedServerCall {
        record,
        mut input,
        filled,
        encoded,
    } = call;
    let corrections = normalize_params(&mut input, tool.param_aliases());
    let ignored = crate::tools::param_alias::undeclared_params(
        &input,
        &tool.input_schema(),
        tool.accepted_undeclared_params(),
    );
    let (_notice, advisory) =
        crate::tools::param_alias::advisory(tool.name(), &corrections, &ignored);
    let result = match (tool.call(input.clone(), ctx).await, advisory) {
        (Ok(mut answer), Some(advisory)) => {
            if let Some(object) = answer.as_object_mut() {
                crate::tools::merge_param_corrections(object, &advisory);
            }
            Ok(answer)
        }
        (Err(e), Some(advisory)) => Err(crate::tools::attach_param_corrections_to_error(
            e,
            Some(&advisory),
        )),
        (result, None) => result,
    };
    record.write(&annotated(&input, &filled, encoded, None), &result);
    outcome_of_result(result)
}

/// Run a server `tool` for the door on `ctx`, the server's context: the input stages, the tool's
/// own aliases, the tool's `call` itself, one usage row for `project`, and the answer as the tool
/// returned it. The server's dispatcher buffers a large result under an `@tool_*` handle, and a
/// handle does not outlive this process, so the door prints the whole value. It takes no write lock
/// and adds no guide: only read tools are in [`SERVER_CALLABLE`]. The door itself runs the two
/// halves apart ([`server_outcome`] builds the context between them); this is their composition,
/// for a test that already holds a context.
#[cfg(test)]
pub(crate) async fn call_server_tool(
    tool: &dyn crate::tools::Tool,
    ctx: &crate::tools::ToolContext,
    project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>,
    raw_input: &str,
    texts: &[TextArg],
    encoded: bool,
    stdin: &mut dyn std::io::Read,
) -> Outcome {
    match prepare_server_call(tool, project, raw_input, texts, encoded, stdin) {
        Ok(call) => run_server_call(tool, ctx, call).await,
        Err(answer) => answer,
    }
}

/// [`call_server_tool`] on the project the door runs against: `--project`, else the repository
/// root at or above the process's cwd, as [`open_ctx`] resolves it. The input is refused before the
/// context is built.
async fn server_outcome(
    args: &CallArgs,
    tool: std::sync::Arc<dyn crate::tools::Tool>,
    raw: &str,
    texts: &[TextArg],
) -> Outcome {
    let Some(project) = crate::librarian::current_project::current_project_for(
        args.project.clone(),
        std::env::current_dir().ok(),
        &crate::librarian::workspace::WorkspaceConfig::default(),
    ) else {
        return failure(
            "no project: run `codescout call` inside a project or name one with `--project <dir>`",
            None,
        );
    };
    let root = project.abs_path.clone();
    let call = match prepare_server_call(
        &*tool,
        Some(std::sync::Arc::new(project)),
        raw,
        texts,
        args.encoded,
        &mut std::io::stdin(),
    ) {
        Ok(call) => call,
        Err(answer) => return answer,
    };
    let ctx = match if needs_member_list(raw, texts) {
        crate::cli::tool_ctx::server_tool_ctx(&root).await
    } else {
        crate::cli::tool_ctx::lookup_tool_ctx(&root).await
    } {
        Ok(ctx) => ctx,
        Err(e) => return failure_of(e),
    };
    run_server_call(&*tool, &ctx, call).await
}

/// Does this input need the workspace's member list? Only an explicit `project_id` does: the
/// search resolves it against the members (to re-root a member's paths), and the one-shot walk
/// that builds the list is most of the door's wall time. Anything else gets the cheap context.
fn needs_member_list(raw: &str, texts: &[TextArg]) -> bool {
    texts.iter().any(|t| t.field == "project_id")
        || serde_json::from_str::<Value>(raw)
            .ok()
            .is_some_and(|v| v.get("project_id").is_some_and(|id| !id.is_null()))
}

/// A librarian tool by name, or `None` when `tool` is not registered.
fn registered_tool(tool: &str) -> Option<std::sync::Arc<dyn crate::librarian::tools::Tool>> {
    all_tools().into_iter().find(|t| t.name() == tool)
}

/// Run `tool` on `input` as the door does, and record the call: the parameter aliases are applied,
/// the tool runs under the write lock when the call is a write, one `usage.db` row is written with
/// `_door.via` set to `via`, and the answer carries the door's guide. The door's own [`call_tool`]
/// and the `codescout doc` verbs both end here, so the row and the guide exist once.
///
/// `input` is the tool's argument object, already complete. A tool that errs and a refusal at the
/// write lock come back as `Err` after the failed row is written; a `tool` that is not registered
/// comes back as `Err` and leaves no row; so does a `tool` that is not in [`CALLABLE_TOOLS`], in
/// every build, before anything runs or is written.
///
/// This is the tail of the door, not all of it: the control-character guard, the `--text` fields
/// and the `workspace` refusal run only in [`call_tool`], not here.
///
/// The session id is the process's harness session ([`crate::session_key::harness_session_id`]) and
/// the guide ledger is the process's own ([`guide_hints_dir`]); [`run_recorded_in`] takes both as
/// arguments.
pub(crate) async fn run_recorded(
    ctx: &ToolContext,
    tool: &str,
    input: Value,
    via: &'static str,
) -> anyhow::Result<Value> {
    let guide_session = crate::session_key::harness_session_id();
    let usage_session = crate::usage::door::door_session_id_from_env();
    let client = crate::usage::door::door_client_from_env();
    run_recorded_with_client(
        ctx,
        tool,
        input,
        via,
        guide_session,
        usage_session,
        guide_hints_dir(),
        client,
    )
    .await
}

/// [`run_recorded`] with the session id and the guide ledger directory given, so a test neither
/// reads the live session from the environment nor writes the real ledger.
#[cfg(test)]
pub(crate) async fn run_recorded_in(
    ctx: &ToolContext,
    tool: &str,
    input: Value,
    via: &'static str,
    session: Option<String>,
    hints_dir: Option<PathBuf>,
) -> anyhow::Result<Value> {
    run_recorded_with_client(
        ctx,
        tool,
        input,
        via,
        session.clone(),
        session,
        hints_dir,
        crate::usage::door::DEFAULT_DOOR_CLIENT.to_string(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_recorded_with_client(
    ctx: &ToolContext,
    tool: &str,
    input: Value,
    via: &'static str,
    guide_session: Option<String>,
    usage_session: Option<String>,
    hints_dir: Option<PathBuf>,
    client_name: String,
) -> anyhow::Result<Value> {
    if !CALLABLE_TOOLS.contains(&tool) {
        anyhow::bail!(
            "`{tool}` is not callable through the door; callable tools: {}",
            CALLABLE_TOOLS.join(", ")
        );
    }
    let Some(inner) = registered_tool(tool) else {
        anyhow::bail!("`{tool}` is not a registered tool");
    };
    let record = CallRecord::build(
        ctx.current_project.clone(),
        tool,
        guide_session,
        usage_session,
        hints_dir,
        client_name,
    );
    run_recorded_tail(
        ctx,
        &record,
        tool,
        &*inner,
        input,
        &[],
        false,
        Some(via),
        false,
    )
    .await
}

/// The tail that [`call_tool`] and [`run_recorded`] share: alias normalisation, the tool under its
/// write lock (which the caller took already when `lock_held`), the usage row, the guide.
#[allow(clippy::too_many_arguments)]
async fn run_recorded_tail(
    ctx: &ToolContext,
    record: &CallRecord<'_>,
    tool: &str,
    inner: &dyn crate::librarian::tools::Tool,
    mut input: Value,
    filled: &[String],
    encoded: bool,
    via: Option<&str>,
    lock_held: bool,
) -> anyhow::Result<Value> {
    normalize_params(&mut input, librarian_param_aliases(tool));

    // From here the call reaches the tool: a refusal at the lock is a failed call and is recorded
    // with it. The recording never changes what is printed (a failure of its own goes to stderr).
    let mut result = run_tool(ctx, tool, inner, input.clone(), lock_held).await;
    // The latency is the tool's: taken before the guide and the teach lines are added.
    let latency_ms = record.elapsed_ms();
    // The guide and the teach lines are part of what the agent receives, so they come before the
    // record measures the answer (`output_bytes`). They never change the rest of the row: it holds
    // the input and the outcome, and both are fixed by now.
    if let Ok(answer) = result.as_mut() {
        attach_door_guide(
            answer,
            tool,
            &input,
            record.guide_session_id.as_deref(),
            record.hints_dir.clone(),
        );
        let root = std::env::current_dir()
            .ok()
            .and_then(|d| crate::librarian::current_project::lookup_git_root(&d));
        attach_door_teach(
            answer,
            tool,
            &input,
            record.guide_session_id.as_deref(),
            record.hints_dir.clone(),
            root.as_deref(),
        );
    }
    record.write_after(
        &annotated(&input, filled, encoded, via),
        &result,
        latency_ms,
    );
    if tool == "doc"
        && crate::librarian::adapter::doc_call_can_write(&input)
        && result
            .as_ref()
            .ok()
            .is_some_and(crate::librarian::adapter::doc_write_result_mutated)
    {
        if let Some(project) = ctx.current_project.as_deref() {
            crate::librarian::tools::reindex_derived::spawn_background_sync(&project.git_root);
        }
    }
    result
}

/// The write lock for a call the server would also treat as a write (held until the tool body
/// returns; a read takes none, and `librarian(action="reindex")` takes its own vectors lock
/// instead of `.codescout/write.lock`), then the tool's own `call`. `lock_held`: the caller holds the
/// lock, and a second take in one process would wait for the first until the timeout.
async fn run_tool(
    ctx: &ToolContext,
    tool: &str,
    inner: &dyn crate::librarian::tools::Tool,
    input: Value,
    lock_held: bool,
) -> anyhow::Result<Value> {
    let _lock = if librarian_call_is_write(tool, &input) {
        refuse_when_writes_are_off(ctx, tool)?;
        // Refuse an un-opted-in checkout before taking the project write lock, so exit 2 writes
        // nothing (no `.codescout/write.lock` or `write.lock.holder` left untracked in a repo that
        // never adopted codescout). When `repo` is set, leave the check to the handler so a foreign
        // `repo` is still refused before opt-in (E7c-1 R8).
        if tool == "doc" && input.get("repo").is_none() {
            crate::librarian::tools::derived_checkout_for_write(ctx)?;
        }
        if !lock_held && librarian_call_takes_write_lock(tool, &input) {
            let action = input.get("action").and_then(Value::as_str).unwrap_or("");
            Some(write_lock::take(ctx, &format!("call {tool}.{action}")).await?)
        } else {
            None
        }
    } else {
        None
    };
    inner.call(ctx, input).await
}

/// A write-class call is refused when the project's `security.file_write_enabled` is false, with
/// the text the server's access gate gives (`check_tool_access`). A call outside every project has
/// no config to read and is not gated. A read-only activation is MCP session state and does not
/// reach the door.
pub(crate) fn refuse_when_writes_are_off(ctx: &ToolContext, tool: &str) -> anyhow::Result<()> {
    let Some(project) = ctx.current_project.as_ref() else {
        return Ok(());
    };
    let root = &project.abs_path;
    let config = crate::config::project::ProjectConfig::load_or_default(root)?;
    let mut security = config.security.to_path_security_config();
    security.write_block = crate::util::path_security::WriteBlockCause::classify(
        config.security.file_write_enabled,
        false,
    )
    .map(|cause| crate::util::path_security::WriteBlock {
        root: root.clone(),
        cause,
    });
    crate::util::path_security::check_tool_access(tool, true, &security)
}

/// Where the guide ledgers live: the directory the MCP server keeps its own in.
pub(crate) fn guide_hints_dir() -> Option<PathBuf> {
    crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("guide_hints"))
}

/// The writer's line, through the door: a `doc create` whose answer names a live spec or plan with
/// no anchors carries the S6 line, once per session and document.
pub(crate) fn attach_door_teach(
    answer: &mut Value,
    tool: &str,
    input: &Value,
    session: Option<&str>,
    dir: Option<PathBuf>,
    root: Option<&Path>,
) {
    let (Some(session), Some(root)) = (session.filter(|s| !s.is_empty()), root) else {
        return;
    };
    if tool != "doc" || input.get("action").and_then(Value::as_str) != Some("create") {
        return;
    }
    let Some(rel) = answer
        .get("rel_path")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return;
    };
    if !crate::librarian::lifecycle::anchor::document::lacks_anchors(root, &rel) {
        return;
    }
    let mut ledger = GuideLedger::load(&format!("door-{session}"), dir);
    let text = {
        let ctx = PostCtx {
            selector: None,
            value: answer,
            content_topic: None,
            overflowing: false,
            anchored_path: None,
            anchored: &[],
            doc_drift: None,
            doc_unanchored: Some(&rel),
        };
        match crate::engines::emitters::emit_anchor_teach(&ctx, &mut ledger) {
            Emitted::Claimed(emission) => emission
                .blocks
                .iter()
                .filter_map(|block| block.as_text().map(|t| t.text.trim_start().to_string()))
                .collect::<Vec<_>>()
                .join("\n"),
            Emitted::Declined => String::new(),
        }
    };
    if text.is_empty() {
        return;
    }
    let joined = match answer.get("_guide").and_then(Value::as_str) {
        Some(earlier) if !earlier.is_empty() => format!("{earlier}\n{text}"),
        _ => text,
    };
    answer["_guide"] = Value::String(joined);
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
            anchored_path: None,
            anchored: &[],
            doc_drift: None,
            doc_unanchored: None,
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
    if let Some(t) = server_tool(tool) {
        return Outcome {
            code: 0,
            stdout: t.input_schema().to_string(),
        };
    }
    match all_tools().into_iter().find(|t| t.name() == tool) {
        Some(t) => Outcome {
            code: 0,
            stdout: t.input_schema().to_string(),
        },
        None => failure(format!("`{tool}` is not a registered tool"), None),
    }
}
/// The text help of `tool` (`help`), or of one of its actions (`help <action>`).
fn help_outcome(tool: &str, action: Option<&str>) -> Outcome {
    if let Some(refusal) = refuse_uncallable(tool) {
        return refusal;
    }
    if let Some(t) = server_tool(tool) {
        let (code, stdout) = super::call_help::render(tool, &t.input_schema(), action);
        return Outcome { code, stdout };
    }
    match all_tools().into_iter().find(|t| t.name() == tool) {
        Some(t) => {
            let (code, stdout) = super::call_help::render(tool, &t.input_schema(), action);
            Outcome { code, stdout }
        }
        None => failure(format!("`{tool}` is not a registered tool"), None),
    }
}

/// The answer to the input `{"action":"help", "topic": <action>}`, or `None` for any other action.
///
/// Only `topic`, a string, may stand beside `action`. Any other field would be ignored, and an
/// ignored field reads as one that took effect, so the door refuses it.
fn json_help(tool: &str, input: &Value) -> Option<Outcome> {
    if input.get("action").and_then(Value::as_str) != Some("help") {
        return None;
    }
    let object = input.as_object()?;
    let hint = || Some(format!("codescout call {tool} help [<action>]"));
    let extra: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|key| !matches!(*key, "action" | "topic"))
        .collect();
    if !extra.is_empty() {
        return Some(failure(
            format!("`help` reads only `topic`; remove: {}", extra.join(", ")),
            hint(),
        ));
    }
    let topic = match object.get("topic") {
        None => None,
        Some(Value::String(action)) => Some(action.as_str()),
        Some(_) => {
            return Some(failure(
                "`topic` must be a string: the name of an action",
                hint(),
            ))
        }
    };
    Some(help_outcome(tool, topic))
}

/// The `action` of an inline or file input, when it parses as JSON and names one.
fn action_of(raw: &str) -> Option<String> {
    let value = serde_json::from_str::<Value>(raw).ok()?;
    value.get("action")?.as_str().map(str::to_string)
}

/// `action` receives the action the input names: an inline input is read at once, and an `@<file>` or
/// `-` input is read once its text is in hand, so [`outcome_of`] can name the action in `see`.
async fn outcome_inner(args: &CallArgs, action: &mut Option<String>) -> Outcome {
    if args.schema {
        return schema_outcome(&args.tool);
    }
    if let Some(refusal) = refuse_uncallable(&args.tool) {
        return refusal;
    }
    if args.input.as_deref() == Some("help") {
        if !args.text.is_empty() {
            return failure(
                "`help` reads no `--text`: it would be ignored",
                Some(format!("codescout call {} help [<action>]", args.tool)),
            );
        }
        return help_outcome(&args.tool, args.topic.as_deref());
    }
    if args.topic.is_some() {
        return failure(
            "a third argument is read only after the input `help`",
            Some(format!("codescout call {} help <action>", args.tool)),
        );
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
    let texts: Vec<TextArg> = args
        .text
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[field, source]| TextArg {
            field: field.clone(),
            source: source.clone(),
            inline: false,
        })
        .collect();
    // Before anything is read: stdin has one reader.
    if let Err(error) = check_stdin_use(raw == "-", &texts) {
        return failure(error, None);
    }
    let raw = match read_at_or_stdin(raw) {
        Ok(s) => s,
        Err(e) => return failure(format!("{e:#}"), None),
    };
    *action = action_of(&raw);
    if let Some(tool) = server_tool(&args.tool) {
        return server_outcome(args, tool, &raw, &texts).await;
    }
    let opts = CommonOpts {
        project: args.project.clone(),
        json: true,
        no_color: true,
    };
    let ctx = match open_ctx(&opts).await {
        Ok(c) => c,
        Err(e) => return failure_of(e),
    };
    call_tool(
        &ctx,
        &args.tool,
        &raw,
        &texts,
        args.encoded,
        &mut std::io::stdin(),
    )
    .await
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

/// The door's answer to `args`, with the `see` key on a refusal (see [`with_see`]). `--schema` prints
/// the schema as it is.
async fn outcome_of(args: &CallArgs) -> Outcome {
    // An inline input names its action before anything runs; a file or stdin input names it once
    // `outcome_inner` has read it.
    let mut action = args.input.as_deref().and_then(action_of);
    let out = outcome_inner(args, &mut action).await;
    if args.schema {
        return out;
    }
    with_see(out, &args.tool, action.as_deref())
}

/// Add the `see` key to a refusal: the help command that answers it, `codescout call <tool> help
/// <action>` when `action` is one of the tool's actions, `codescout call <tool> help` otherwise, and
/// `codescout call --help` for a tool the door does not run. Success, a body that is not a JSON
/// object (the help text) and a body that already has a `see` come back as they are. The tool's own
/// `hint` is never touched.
fn with_see(out: Outcome, tool: &str, action: Option<&str>) -> Outcome {
    if out.code == 0 {
        return out;
    }
    let Ok(Value::Object(mut body)) = serde_json::from_str::<Value>(&out.stdout) else {
        return out;
    };
    if body.contains_key("see") {
        return out;
    }
    let see = if !is_callable(tool) {
        "codescout call --help".to_string()
    } else {
        match action.filter(|a| tool_actions(tool).iter().any(|k| k == a)) {
            Some(a) => format!("codescout call {tool} help {a}"),
            None => format!("codescout call {tool} help"),
        }
    };
    body.insert("see".into(), Value::String(see));
    Outcome {
        code: out.code,
        stdout: Value::Object(body).to_string(),
    }
}

/// The actions of `tool`: the schema's `action` enum; empty for a tool that is not registered.
fn tool_actions(tool: &str) -> Vec<String> {
    all_tools()
        .into_iter()
        .find(|t| t.name() == tool)
        .and_then(|t| {
            t.input_schema()["properties"]["action"]["enum"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
        })
        .unwrap_or_default()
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

    // ---- the writer's line, through the door: `doc create` of a spec with no anchors ----

    const TEACH_SPEC: &str = "docs/superpowers/specs/s.md";

    fn root_with_spec(text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(TEACH_SPEC);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
        dir
    }

    fn created() -> Value {
        json!({"key": "s", "rel_path": TEACH_SPEC})
    }

    fn create() -> Value {
        json!({"action": "create", "kind": "spec", "rel_path": TEACH_SPEC})
    }

    #[test]
    fn a_created_spec_with_no_anchors_gets_the_line_once_per_session() {
        let root = root_with_spec("---\nstatus: draft\n---\n# S\n");
        let (_dir, hints) = hints();
        let mut first = created();
        attach_door_teach(
            &mut first,
            "doc",
            &create(),
            Some("sess-1"),
            hints.clone(),
            Some(root.path()),
        );
        let text = guide(&first).expect("the first create carries the line");
        assert!(
            text.contains(&format!(
                "codescout anchors {TEACH_SPEC} --anchor path#symbol (or path:line)"
            )),
            "{text}"
        );
        assert_eq!(
            first["rel_path"],
            json!(TEACH_SPEC),
            "the result is still there"
        );
        let mut again = created();
        attach_door_teach(
            &mut again,
            "doc",
            &create(),
            Some("sess-1"),
            hints.clone(),
            Some(root.path()),
        );
        assert_eq!(again, created(), "the same document twice adds nothing");
        let mut other_session = created();
        attach_door_teach(
            &mut other_session,
            "doc",
            &create(),
            Some("sess-2"),
            hints,
            Some(root.path()),
        );
        assert!(guide(&other_session).is_some(), "another session is taught");
    }

    #[test]
    fn the_line_joins_a_guide_the_answer_already_carries() {
        let root = root_with_spec("# S\n");
        let (_dir, hints) = hints();
        let mut a = created();
        a["_guide"] = json!("an earlier guide");
        attach_door_teach(
            &mut a,
            "doc",
            &create(),
            Some("s"),
            hints,
            Some(root.path()),
        );
        let text = guide(&a).unwrap();
        assert!(text.starts_with("an earlier guide\n"), "{text}");
        assert!(text.contains("this document has no anchors"), "{text}");
    }

    #[test]
    fn nothing_is_added_for_an_anchored_spec_another_action_another_tool_or_no_session() {
        let hash = "0".repeat(64);
        let anchored = root_with_spec(&format!(
            "---\nstatus: draft\nanchors:\n- src/a.rs#f sha256:{hash}\n---\n"
        ));
        let bare = root_with_spec("---\nstatus: draft\n---\n");
        let (_dir, hints) = hints();
        let cases: [(&Path, &str, Value, Option<&str>); 5] = [
            (anchored.path(), "doc", create(), Some("s")),
            (bare.path(), "doc", json!({"action": "find"}), Some("s")),
            (bare.path(), "doc", json!({"action": "update"}), Some("s")),
            (bare.path(), "librarian", create(), Some("s")),
            (bare.path(), "doc", create(), None),
        ];
        for (root, tool, input, session) in cases {
            let mut a = created();
            attach_door_teach(&mut a, tool, &input, session, hints.clone(), Some(root));
            assert_eq!(a, created(), "{tool} {input} {session:?}");
        }
        let mut control = created();
        attach_door_teach(
            &mut control,
            "doc",
            &create(),
            Some("s"),
            hints,
            Some(bare.path()),
        );
        assert!(
            guide(&control).is_some(),
            "the control: the bare spec teaches"
        );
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

#[cfg(test)]
mod annotated_tests {
    use super::*;

    fn input() -> Value {
        json!({"action": "get", "id": "x"})
    }

    #[test]
    fn annotated_marks_the_form_of_a_verb_call() {
        let recorded = annotated(&input(), &[], false, Some("doc-verb"));
        assert_eq!(
            recorded["_door"],
            json!({"text": [], "encoded": false, "via": "doc-verb"})
        );
    }

    #[test]
    fn annotated_without_text_encoded_or_via_adds_no_door_key() {
        let recorded = annotated(&input(), &[], false, None);
        assert!(recorded.get("_door").is_none(), "{recorded}");
        assert_eq!(recorded, input());
    }

    #[test]
    fn annotated_keeps_text_and_encoded_when_there_is_no_via() {
        let recorded = annotated(&input(), &["/body".to_string()], true, None);
        assert_eq!(
            recorded["_door"],
            json!({"text": ["/body"], "encoded": true})
        );
        assert!(recorded["_door"].get("via").is_none());
    }
}
#[cfg(test)]
mod help_route_tests {
    use super::*;

    fn args(input: Option<&str>, topic: Option<&str>, project: Option<PathBuf>) -> CallArgs {
        CallArgs {
            tool: "doc".into(),
            input: input.map(str::to_string),
            topic: topic.map(str::to_string),
            schema: false,
            project,
            text: vec![],
            encoded: false,
        }
    }

    #[tokio::test]
    async fn help_needs_no_project() {
        let empty = tempfile::tempdir().unwrap();
        let out = outcome_of(&args(Some("help"), None, Some(empty.path().to_path_buf()))).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.starts_with("codescout call doc:"),
            "{}",
            out.stdout
        );
        assert!(
            std::fs::read_dir(empty.path()).unwrap().next().is_none(),
            "help must not create project state"
        );
    }

    #[tokio::test]
    async fn a_topic_after_help_names_the_action_to_explain() {
        let out = outcome_of(&args(Some("help"), Some("get"), None)).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.starts_with("get: parameters"), "{}", out.stdout);
    }

    #[tokio::test]
    async fn a_topic_after_json_input_is_refused() {
        let out = outcome_of(&args(Some(r#"{"action":"find"}"#), Some("get"), None)).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(out.stdout.contains("help"), "{}", out.stdout);
    }

    #[tokio::test]
    async fn json_help_needs_no_project() {
        let missing = PathBuf::from("/nonexistent-help-project");
        let out = outcome_of(&args(Some(r#"{"action":"help"}"#), None, Some(missing))).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.starts_with("codescout call doc:"),
            "{}",
            out.stdout
        );
    }

    #[tokio::test]
    async fn a_file_input_names_its_action_in_see() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("in.json");
        std::fs::write(&file, r#"{"action":"update"}"#).unwrap();
        let input = format!("@{}", file.display());
        let out = outcome_of(&args(Some(&input), None, Some(dir.path().to_path_buf()))).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["see"], "codescout call doc help update", "{v}");
    }

    #[tokio::test]
    async fn help_refuses_what_it_would_ignore() {
        for input in [
            r#"{"action":"help","topic":5}"#,
            r#"{"action":"help","kind":"bug"}"#,
        ] {
            let out = outcome_of(&args(Some(input), None, None)).await;
            assert_eq!(out.code, 1, "{input}: {}", out.stdout);
            assert!(out.stdout.contains("help"), "{input}: {}", out.stdout);
        }
        let mut with_text = args(Some("help"), None, None);
        with_text.text = vec!["body".into(), "-".into()];
        let out = outcome_of(&with_text).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
    }
}
#[cfg(test)]
mod see_tests {
    use super::*;

    fn see_of(out: &Outcome) -> Option<String> {
        let v: Value = serde_json::from_str(&out.stdout).ok()?;
        v.get("see")?.as_str().map(str::to_string)
    }

    #[test]
    fn a_refusal_gets_see_with_the_action() {
        let out = with_see(failure("e", None), "doc", Some("update"));
        assert_eq!(out.code, 1);
        assert_eq!(
            see_of(&out).as_deref(),
            Some("codescout call doc help update")
        );
    }

    #[test]
    fn an_unknown_action_gets_see_without_it() {
        let out = with_see(failure("e", None), "doc", Some("frob"));
        assert_eq!(see_of(&out).as_deref(), Some("codescout call doc help"));
        let out = with_see(failure("e", None), "doc", None);
        assert_eq!(see_of(&out).as_deref(), Some("codescout call doc help"));
    }

    #[test]
    fn an_uncallable_tool_points_at_the_call_help() {
        let out = with_see(failure("e", None), "nope", None);
        assert_eq!(see_of(&out).as_deref(), Some("codescout call --help"));
    }

    #[test]
    fn see_never_replaces_the_tool_hint() {
        let out = with_see(failure("e", Some("h".into())), "doc", Some("get"));
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["hint"], "h", "{v}");
        assert!(v.get("see").is_some(), "{v}");
        assert_eq!(v["error"], "e");
        assert_eq!(v["ok"], false);
    }

    #[test]
    fn a_see_the_tool_already_set_is_kept() {
        let stdout = json!({"ok": false, "error": "e", "see": "mine"}).to_string();
        let out = with_see(Outcome { code: 1, stdout }, "doc", Some("get"));
        assert_eq!(see_of(&out).as_deref(), Some("mine"));
    }

    #[test]
    fn success_and_help_text_are_unchanged() {
        let ok = json!({"count": 0}).to_string();
        let out = with_see(
            Outcome {
                code: 0,
                stdout: ok.clone(),
            },
            "doc",
            Some("find"),
        );
        assert_eq!((out.code, out.stdout), (0, ok));
        let text = "unknown action 'frob' — expected one of: find, get\n".to_string();
        let out = with_see(
            Outcome {
                code: 2,
                stdout: text.clone(),
            },
            "doc",
            Some("frob"),
        );
        assert_eq!((out.code, out.stdout), (2, text));
    }
}

#[cfg(test)]
mod uncallable_tool_tests {
    use super::*;

    /// A scratch project with a `usage.db` (so a row WOULD be written) and a context over it.
    /// The directory lives as long as the guard.
    pub(super) fn project_with_usage_db() -> (tempfile::TempDir, ToolContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        drop(crate::usage::db::open_db(&root).unwrap());
        let project = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path: root.clone(),
            git_root: root,
            main_root: None,
            umbrella: None,
        });
        let ctx = crate::librarian::tools::TestToolContextBuilder::new()
            .with_current_project(project)
            .build();
        (dir, ctx)
    }

    pub(super) fn rows(dir: &tempfile::TempDir) -> i64 {
        rusqlite::Connection::open(dir.path().join(".codescout/usage.db"))
            .unwrap()
            .query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0))
            .unwrap()
    }

    // mutation: turn the hard check in `run_recorded_in` back into a `debug_assert!` (a release
    // build then runs the registered `librarian` tool and writes a row), or move the check below
    // `CallRecord::start_with`/`run_recorded_tail`; the `memory` case then fails (a debug build
    // panics on the assert, which is the same defect seen from a debug build).
    #[tokio::test]
    async fn a_tool_outside_callable_tools_is_refused_before_a_row_or_a_ledger_file_exists() {
        for tool in ["memory", "no_such_tool"] {
            let (dir, ctx) = project_with_usage_db();
            let ledger = dir.path().join("guide_hints");
            assert_eq!(rows(&dir), 0, "control: no row before the call");
            let result = run_recorded_in(
                &ctx,
                tool,
                json!({"action": "get", "id": "x"}),
                "doc-verb",
                Some("sess".to_string()),
                Some(ledger.clone()),
            )
            .await;
            let err = result
                .expect_err("an uncallable tool is an error")
                .to_string();
            assert!(err.contains(tool), "the error names the tool: {err}");
            assert_eq!(rows(&dir), 0, "{tool}: no usage row");
            assert!(!ledger.exists(), "{tool}: no guide ledger file");
        }
    }
    /// `{"action":"help","topic":X}` is answered like `help X`, before the tool runs and without a row.
    #[tokio::test]
    async fn json_help_action_gets_the_same_text_as_the_bare_word() {
        let (dir, ctx) = project_with_usage_db();
        let input = r#"{"action":"help","topic":"get"}"#;
        let out = call_tool(&ctx, "doc", input, &[], false, &mut std::io::empty()).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.starts_with("get: parameters"), "{}", out.stdout);
        assert_eq!(rows(&dir), 0, "a help answer leaves no usage row");
    }
    /// A refusal that reaches the door's answer carries the `see` key, named after the action of an inline
    /// input; the tool's own refusal text stays as it was.
    #[tokio::test]
    async fn a_refused_call_names_the_help_that_answers_it() {
        let (dir, _ctx) = project_with_usage_db();
        let args = CallArgs {
            tool: "doc".into(),
            input: Some(r#"{"action":"update"}"#.into()),
            topic: None,
            schema: false,
            project: Some(dir.path().to_path_buf()),
            text: vec![],
            encoded: false,
        };
        let out = outcome_of(&args).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["see"], "codescout call doc help update", "{v}");
        assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()), "{v}");
    }
}

/// The second family of tools: the server's own tools that the door runs on the server's context.
#[cfg(test)]
mod server_family_tests {
    use super::uncallable_tool_tests::{project_with_usage_db, rows};
    use super::*;

    fn args_for(tool: &str, input: &str, project: &Path) -> CallArgs {
        CallArgs {
            tool: tool.into(),
            input: Some(input.into()),
            topic: None,
            schema: false,
            project: Some(project.to_path_buf()),
            text: vec![],
            encoded: false,
        }
    }

    // mutation: add a name to `SERVER_CALLABLE` and leave `server_tool` without its arm.
    #[test]
    fn every_server_callable_name_resolves() {
        for name in SERVER_CALLABLE {
            let tool = server_tool(name)
                .unwrap_or_else(|| panic!("`{name}` is in SERVER_CALLABLE, server_tool lacks it"));
            assert_eq!(tool.name(), *name);
        }
    }

    // mutation: build the refusal from `CALLABLE_TOOLS` alone.
    #[test]
    fn the_refusal_lists_both_families() {
        let refusal = refuse_uncallable("edit_code").expect("a write tool is refused");
        for name in ["doc", "librarian", "search_by_description"] {
            assert!(refusal.stdout.contains(name), "{name}: {}", refusal.stdout);
        }
    }

    // mutation: let `is_callable` accept every tool the server registers.
    #[tokio::test]
    async fn a_write_tool_is_refused_before_a_context_or_a_row_exists() {
        for tool in ["edit_code", "run_command", "no_such_tool"] {
            let (dir, _ctx) = project_with_usage_db();
            let out = outcome_of(&args_for(tool, r#"{"query":"x"}"#, dir.path())).await;
            assert_eq!(out.code, 1, "{tool}: {}", out.stdout);
            assert!(
                out.stdout.contains("not callable"),
                "{tool}: {}",
                out.stdout
            );
            assert_eq!(rows(&dir), 0, "{tool}: no usage row");
        }
    }

    // mutation: answer `--schema` and `help` from `all_tools()` alone.
    #[test]
    fn the_schema_and_help_of_a_server_tool_are_answered() {
        let schema = schema_outcome("search_by_description");
        assert_eq!(schema.code, 0, "{}", schema.stdout);
        let v: Value = serde_json::from_str(&schema.stdout).expect("the schema is JSON");
        assert!(v["properties"].get("query").is_some(), "{v}");
        let help = help_outcome("search_by_description", None);
        assert_eq!(help.code, 0, "{}", help.stdout);
        assert!(help.stdout.contains("query"), "{}", help.stdout);
    }

    /// A server tool that answers with a fixed value.
    struct Stub {
        name: &'static str,
        answer: Value,
    }

    #[async_trait::async_trait]
    impl crate::tools::Tool for Stub {
        fn name(&self) -> &str {
            self.name
        }
        fn description(&self) -> &str {
            "a stub"
        }
        fn input_schema(&self) -> Value {
            json!({"type": "object", "properties": {"query": {"type": "string"}}})
        }
        async fn call(
            &self,
            _input: Value,
            _ctx: &crate::tools::ToolContext,
        ) -> anyhow::Result<Value> {
            Ok(self.answer.clone())
        }
    }

    fn tool_names(dir: &tempfile::TempDir) -> Vec<String> {
        let conn = rusqlite::Connection::open(dir.path().join(".codescout/usage.db")).unwrap();
        let mut stmt = conn.prepare("SELECT tool_name FROM tool_calls").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    /// The `output_bytes` column of every row, oldest first; NULL reads "not recorded".
    fn output_bytes_of(dir: &tempfile::TempDir) -> Vec<Option<i64>> {
        let conn = rusqlite::Connection::open(dir.path().join(".codescout/usage.db")).unwrap();
        let mut stmt = conn
            .prepare("SELECT output_bytes FROM tool_calls ORDER BY id")
            .unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, Option<i64>>(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    // mutation: leave `output_bytes` out of `CallRecord::write`, or measure the input instead of
    // the answer. FR-3 (`usage.db` cannot show what the agent saw): a `codescout call` row of a
    // server tool carried no `output_bytes` while a `codescout box` row did.
    #[tokio::test]
    async fn a_server_call_records_the_bytes_it_prints() {
        let (dir, lctx) = project_with_usage_db();
        let ctx = crate::cli::tool_ctx::server_tool_ctx(dir.path())
            .await
            .unwrap();
        let stub = Stub {
            name: "search_by_description",
            answer: json!({"results": ["x".repeat(321)]}),
        };
        let out = call_server_tool(
            &stub,
            &ctx,
            lctx.current_project.clone(),
            r#"{"query":"q"}"#,
            &[],
            false,
            &mut std::io::empty(),
        )
        .await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(
            output_bytes_of(&dir),
            [Some(i64::try_from(out.stdout.len()).unwrap())],
            "the column is the length of the stdout the door printed"
        );
    }

    // mutation: record the bytes of an error body too. A failed call prints a body, but the
    // column answers "what the tool returned", and the box door records none for an error.
    #[tokio::test]
    async fn a_refused_call_records_no_output_bytes() {
        let (dir, _ctx) = project_with_usage_db();
        let args = args_for("search_by_description", r#"{"query":""}"#, dir.path());
        let out = outcome_of(&args).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert_eq!(output_bytes_of(&dir), [None]);
    }

    // mutation: write the row before `attach_door_guide` and `attach_door_teach` run, or measure
    // the tool's answer alone. The guide and the teach lines are part of what the agent saw.
    #[tokio::test]
    async fn a_doc_call_records_the_bytes_with_the_guide_it_carries() {
        let (dir, ctx) = project_with_usage_db();
        // `doc` reads come from the derived index, which a repository opts into with a
        // line of its root `.gitignore`.
        std::fs::remove_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["add", ".gitignore"],
            vec![
                "-c",
                "user.email=t@example.test",
                "-c",
                "user.name=t",
                "commit",
                "-q",
                "-m",
                "opt in",
            ],
        ] {
            let status = std::process::Command::new("git")
                .args(&args)
                .current_dir(dir.path())
                .status()
                .unwrap();
            assert!(status.success(), "control: git {args:?}");
        }
        let ledger = dir.path().join("guide_hints");
        let answer = run_recorded_in(
            &ctx,
            "doc",
            json!({"action": "find", "kind": "bug"}),
            "doc-verb",
            Some("sess".to_string()),
            Some(ledger),
        )
        .await
        .expect("a find over an empty project answers");
        assert!(
            answer.get("_guide").is_some(),
            "control: the first doc call of a session carries the guide: {answer}"
        );
        assert_eq!(
            output_bytes_of(&dir),
            [Some(i64::try_from(answer.to_string().len()).unwrap())],
            "the column counts the answer as the agent received it, guide included"
        );
    }

    // mutation: route the answer through the output buffer, as the server's dispatcher does.
    #[tokio::test]
    async fn a_large_answer_is_printed_whole() {
        let (dir, lctx) = project_with_usage_db();
        let ctx = crate::cli::tool_ctx::server_tool_ctx(dir.path())
            .await
            .unwrap();
        let answer = json!({"blob": "x".repeat(50_000)});
        let stub = Stub {
            name: "search_by_description",
            answer: answer.clone(),
        };
        let out = call_server_tool(
            &stub,
            &ctx,
            lctx.current_project.clone(),
            r#"{"query":"q"}"#,
            &[],
            false,
            &mut std::io::empty(),
        )
        .await;
        assert_eq!(
            out.code,
            0,
            "{}",
            out.stdout.chars().take(300).collect::<String>()
        );
        let printed: Value = serde_json::from_str(&out.stdout).expect("one JSON value");
        assert_eq!(printed, answer);
        assert!(printed.get("output_id").is_none());
    }

    // mutation: leave `record.write` out of `call_server_tool`.
    #[tokio::test]
    async fn a_server_call_writes_one_row_named_after_the_tool() {
        let (dir, lctx) = project_with_usage_db();
        let ctx = crate::cli::tool_ctx::server_tool_ctx(dir.path())
            .await
            .unwrap();
        let stub = Stub {
            name: "search_by_description",
            answer: json!({"results": []}),
        };
        let out = call_server_tool(
            &stub,
            &ctx,
            lctx.current_project.clone(),
            r#"{"query":"q"}"#,
            &[],
            false,
            &mut std::io::empty(),
        )
        .await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(tool_names(&dir), ["call:search_by_description"]);
    }

    // mutation: answer "not a registered tool" for a server tool, as `call_tool` does for it.
    #[tokio::test]
    async fn a_server_tools_own_refusal_is_printed_and_recorded() {
        let (dir, _ctx) = project_with_usage_db();
        let args = args_for("search_by_description", r#"{"query":""}"#, dir.path());
        let out = outcome_of(&args).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        let v: Value = serde_json::from_str(&out.stdout).expect("one JSON value");
        assert_eq!(v["ok"], false, "{v}");
        assert!(
            v["error"].as_str().is_some_and(|e| e.contains("non-empty")),
            "{v}"
        );
        assert_eq!(tool_names(&dir), ["call:search_by_description"]);
    }

    // mutation: leave the undeclared-argument notice out of the success path of `call_server_tool`.
    #[tokio::test]
    async fn an_argument_the_tool_does_not_have_is_named_in_the_answer() {
        let (dir, lctx) = project_with_usage_db();
        let ctx = crate::cli::tool_ctx::server_tool_ctx(dir.path())
            .await
            .unwrap();
        let stub = Stub {
            name: "search_by_description",
            answer: json!({"results": []}),
        };
        async fn run(
            stub: &Stub,
            ctx: &crate::tools::ToolContext,
            project: Option<std::sync::Arc<crate::librarian::current_project::CurrentProject>>,
            raw: &str,
        ) -> Outcome {
            let mut stdin = std::io::empty();
            call_server_tool(stub, ctx, project, raw, &[], false, &mut stdin).await
        }
        let project = lctx.current_project.clone();
        let typo = run(&stub, &ctx, project.clone(), r#"{"query":"q","limt":3}"#).await;
        assert_eq!(typo.code, 0, "{}", typo.stdout);
        let v: Value = serde_json::from_str(&typo.stdout).expect("one JSON value");
        assert_eq!(v["results"], json!([]), "the answer is kept: {v}");
        assert_eq!(
            v["corrections"]["param_aliases"]["ignored"],
            json!(["limt"]),
            "{v}"
        );
        // The control: a call with declared arguments only keeps the answer's own shape.
        let clean = run(&stub, &ctx, project, r#"{"query":"q"}"#).await;
        let v: Value = serde_json::from_str(&clean.stdout).expect("one JSON value");
        assert_eq!(v, json!({"results": []}));
    }

    // mutation: leave the undeclared-argument notice out of the error path of `call_server_tool`.
    #[tokio::test]
    async fn a_refusal_names_an_argument_the_tool_does_not_have() {
        let (dir, _ctx) = project_with_usage_db();
        let args = args_for(
            "search_by_description",
            r#"{"query":"","limt":3}"#,
            dir.path(),
        );
        let out = outcome_of(&args).await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(out.stdout.contains("limt"), "{}", out.stdout);
    }

    // mutation: build the context before `prepare_input`, as `server_outcome` did.
    #[tokio::test]
    async fn a_bad_input_is_refused_before_a_context_is_built() {
        let lock = |d: &tempfile::TempDir| d.path().join(".codescout/write.lock");
        let (a, _ca) = project_with_usage_db();
        let bad = outcome_of(&args_for(
            "search_by_description",
            "\u{7b}not json",
            a.path(),
        ))
        .await;
        assert_eq!(bad.code, 1, "{}", bad.stdout);
        assert_eq!(rows(&a), 1, "the refusal is a recorded call");
        assert!(
            !lock(&a).exists(),
            "no context was built for a refused input"
        );
        // The control: a call that reaches the tool builds a context, and that creates the lock.
        let (b, _cb) = project_with_usage_db();
        let ok = outcome_of(&args_for(
            "search_by_description",
            r#"{"query":""}"#,
            b.path(),
        ))
        .await;
        assert_eq!(ok.code, 1, "{}", ok.stdout);
        assert!(
            lock(&b).exists(),
            "the control: a built context leaves write.lock"
        );
    }

    // mutation: resolve the project of the row from the process's cwd, not from `--project`.
    #[tokio::test]
    async fn project_flag_picks_the_project_of_the_row() {
        let (a, _ctx_a) = project_with_usage_db();
        let (b, _ctx_b) = project_with_usage_db();
        let out = outcome_of(&args_for(
            "search_by_description",
            r#"{"query":""}"#,
            a.path(),
        ))
        .await;
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert_eq!((rows(&a), rows(&b)), (1, 0));
    }

    // mutation: make `needs_member_list` always true, or always false.
    #[test]
    fn only_an_input_naming_a_project_id_needs_the_member_list() {
        let none: &[TextArg] = &[];
        assert!(!needs_member_list(r#"{"query":"x"}"#, none));
        assert!(needs_member_list(
            r#"{"query":"x","project_id":"member"}"#,
            none
        ));
        // Not JSON, or not an object: the input stages refuse it, so the cheap context is right.
        // The escape is the open-brace character. tests/tool_reachability.rs strips a cfg(test)
        // block by counting braces, so a literal brace with no partner, here or in a comment,
        // keeps this module's `Stub` in view as a production tool.
        assert!(!needs_member_list("\u{7b}not json", none));
        assert!(!needs_member_list("[1]", none));
        let by_text = [TextArg {
            field: "project_id".into(),
            source: "-".into(),
            inline: false,
        }];
        assert!(needs_member_list(r#"{"query":"x"}"#, &by_text));
    }

    // The stages are the ones `doc` has: a refusal of the parse or of the control-character guard
    // is a recorded failed call; the `workspace` refusal writes no row, as for `doc`.
    #[tokio::test]
    async fn a_bad_input_is_refused_for_a_server_tool() {
        for (raw, added) in [
            ("\u{7b}not json", 1),
            (r#"{"query":"C:\temp"}"#, 1),
            (r#"{"query":"x","workspace":"/tmp"}"#, 0),
        ] {
            let (dir, _ctx) = project_with_usage_db();
            let out = outcome_of(&args_for("search_by_description", raw, dir.path())).await;
            assert_eq!(out.code, 1, "{raw}: {}", out.stdout);
            assert_eq!(rows(&dir), added, "{raw}");
        }
    }

    struct StubLibTool {
        called: std::sync::atomic::AtomicBool,
    }

    #[async_trait::async_trait]
    impl crate::librarian::tools::Tool for StubLibTool {
        fn name(&self) -> &'static str {
            "librarian"
        }
        fn description(&self) -> &'static str {
            "stub librarian"
        }
        fn input_schema(&self) -> Value {
            json!({"type": "object"})
        }
        async fn call(&self, _ctx: &ToolContext, _args: Value) -> anyhow::Result<Value> {
            self.called.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(json!({"ok": true}))
        }
    }

    #[tokio::test]
    async fn run_tool_refuses_reindex_when_file_writes_are_disabled() {
        let (dir, ctx) = project_with_usage_db();
        std::fs::write(
            dir.path().join(".codescout/project.toml"),
            "[project]\nname = \"t\"\n\n[security]\nfile_write_enabled = false\n",
        )
        .unwrap();
        let stub = StubLibTool {
            called: std::sync::atomic::AtomicBool::new(false),
        };

        let err = run_tool(
            &ctx,
            "librarian",
            &stub,
            json!({"action": "reindex"}),
            false,
        )
        .await
        .expect_err("file_write_enabled = false must still refuse reindex");
        assert!(
            err.to_string().to_lowercase().contains("write"),
            "refusal should mention writes disabled: {err}"
        );
        assert!(
            !stub.called.load(std::sync::atomic::Ordering::SeqCst),
            "refused call must not invoke the tool body"
        );
    }

    #[tokio::test]
    async fn run_tool_reindex_does_not_block_on_held_write_lock() {
        let (dir, ctx) = project_with_usage_db();
        std::fs::write(
            dir.path().join(".codescout/project.toml"),
            "[project]\nname = \"t\"\n\n[security]\nwrite_lock_timeout_secs = 1\n",
        )
        .unwrap();
        let _held =
            write_lock::take_at(dir.path(), std::time::Duration::from_secs(1), "test-holder")
                .await
                .expect("holder takes write.lock");

        let stub = StubLibTool {
            called: std::sync::atomic::AtomicBool::new(false),
        };
        let started = std::time::Instant::now();
        let out = run_tool(
            &ctx,
            "librarian",
            &stub,
            json!({"action": "reindex"}),
            false,
        )
        .await
        .expect("reindex must succeed while write.lock is held");
        assert_eq!(out, json!({"ok": true}));
        assert!(stub.called.load(std::sync::atomic::Ordering::SeqCst));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "reindex must not wait on write.lock: {:?}",
            started.elapsed()
        );

        // Control: a librarian write that still takes write.lock is blocked while it is held.
        let blocked_stub = StubLibTool {
            called: std::sync::atomic::AtomicBool::new(false),
        };
        let err = run_tool(
            &ctx,
            "librarian",
            &blocked_stub,
            json!({"action": "link_scan", "write": true}),
            false,
        )
        .await
        .expect_err("link_scan(write=true) must still wait on and fail against a held write.lock");
        assert!(
            err.to_string().contains("test-holder"),
            "control error should name the write.lock holder: {err}"
        );
        assert!(
            !blocked_stub
                .called
                .load(std::sync::atomic::Ordering::SeqCst),
            "blocked call must not invoke the tool body"
        );
    }
}
