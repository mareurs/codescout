//! RunCommand tool — executes shell commands with buffered output, interactive
//! mode, background tasks, and session-scoped @cmd_* ref buffers.

mod attribution;
mod inner;
mod interactive;
mod observe;
mod output;

use crate::tools::output_buffer::looks_like_ack_handle;
use inner::run_command_inner;
use interactive::run_command_interactive;
use output::format_run_command;

use super::{parse_bool_param, Tool, ToolContext};
use serde_json::{json, Value};

pub struct RunCommand;

// cap-class: NOT_A_CAP — bounds how many files of one shell command get their anchored-context blocks; the command's output reaches the caller whole, and a file not served arrives on the next call that names it
/// How many files one `run_command` delivers the anchored context of ([`RunCommand::named_files`]).
const SHELL_READ_FILES_DELIVERED: usize = 3;

/// Most background jobs one response lists in `jobs`.
///
/// `jobs` names every live job the command mentions, and each entry carries the job's command, so
/// the list had no size of its own: measured 2026-10-07 through the real tool, `echo hi` naming
/// three jobs of 4 KB commands made a response `call_content` buffered whole under `@tool_*`
/// (12,826 B, `buffered_bytes`), and twenty made 83,427 B. A pending acknowledgement or a timeout
/// in that state hid its own `@ack_*` handle or `timed_out` status inside the buffer. The jobs past
/// this many are counted in `jobs_not_listed`, which names the route that lists any one of them.
/// Eight entries of at most [`JOB_COMMAND_BYTES`] each stay under about 3.3 KB.
// cap-class: RESULT_CAP run_command.jobs_listed — probed
pub(super) const JOBS_LISTED_MAX: usize = 8;

/// Escaped bytes of one job's `command` in `jobs`. The command is the one the caller started the
/// job with, so the elided middle is text the caller already holds; the head and tail say which
/// job it is.
// cap-class: RESULT_CAP run_command.job_command_bytes — probed
pub(super) const JOB_COMMAND_BYTES: usize = 300;

/// A job's command bounded to [`JOB_COMMAND_BYTES`] ESCAPED bytes by eliding its middle, behind a
/// visible marker: a raw-byte cut let a command dense in control characters serialize to six
/// times its budget.
fn clip_job_command(command: &str) -> String {
    crate::util::text::elide_middle_escaped(
        command,
        command.len(),
        JOB_COMMAND_BYTES,
        "command",
        "the rest is the command that started this job",
    )
}

/// The `jobs_not_listed` note when the command names more than [`JOBS_LISTED_MAX`] live jobs:
/// how many are not listed, which ones (those named after the last listed handle, since `jobs`
/// keeps the command's order), and the route that lists any one of them. `None` when all fit.
fn jobs_not_listed(
    job_states: &[(
        String,
        crate::tools::output_buffer::JobState,
        String,
        Option<String>,
    )],
) -> Option<String> {
    let omitted = job_states.len().checked_sub(JOBS_LISTED_MAX)?;
    if omitted == 0 {
        return None;
    }
    let last = &job_states[JOBS_LISTED_MAX - 1].0;
    Some(format!(
        "{omitted} more of the {} jobs this command names are not listed: those named after \
         {last}. A command naming one handle lists its job: run_command(\"true @bg_…\")",
        job_states.len()
    ))
}

/// Envelope keys `shed_envelope_to_fit` sheds, a group at a time and in this order, from a
/// response over the inline limit: the buffer notices first (one per truncated buffer named, so
/// the widest), then the job list, then the timeout note.
const SHED_ORDER: [&[&str]; 3] = [
    &["buffer_truncated"],
    &["jobs", "jobs_not_listed"],
    &["timeout_hint"],
];

/// Measure a response with every envelope key on it, and shed those keys until it fits.
///
/// `handle_successful_output_with` measures the envelope with the response it joins, but can only
/// cut the streams to make room; the pending acknowledgement, the timeout and the background spawn
/// are built without it and got their keys in `call`, unmeasured. Either way a response over the
/// limit was buffered whole under `@tool_*`, and the `@ack_*` handle, `timed_out` status or
/// `@cmd_*` handle the caller must act on was visible only inside it. Measured 2026-10-07 with 45
/// truncated buffers named (one `buffer_truncated` notice each) at the server's buffer capacity:
/// 13,450 B for a pending acknowledgement and 13,720 B for a foreground run (`buffered_bytes`).
///
/// A response that fits is returned untouched. Only envelope keys are shed, so the shape's own
/// keys stay: those are bounded by construction (the reason a command is dangerous is the matched
/// rule's description; a timeout's text names only its seconds) or by the gate that built them. A
/// marker names what was shed and the route that shows it. A response still over the limit with
/// every envelope key shed is left to `call_content`.
fn shed_envelope_to_fit(obj: &mut serde_json::Map<String, Value>) {
    let mut shed: Vec<&str> = Vec::new();
    for group in SHED_ORDER {
        if crate::tools::response_fits(&Value::Object(obj.clone())) {
            return;
        }
        for key in group.iter() {
            if obj.remove(*key).is_some() {
                shed.push(key);
            }
        }
        if !shed.is_empty() {
            obj.insert(
                "envelope_omitted".into(),
                json!(format!(
                    "{} not shown: with them this response was over the inline limit. A command \
                     naming one handle carries its notice and its job: run_command(\"true @bg_…\")",
                    shed.join(", ")
                )),
            );
        }
    }
}

/// Keys `run_command` attaches to EVERY response shape, as one map: `buffer_truncated`, `jobs` and
/// `timeout_hint`. Built for the inline-or-summary gate (`LateKeys::envelope`), which measures them
/// with the response they join, and again by `RunCommand::call` for the shapes that gate never
/// sees. They used to be attached only by `call`, after the gate had sized the response, so a
/// query of a truncated buffer that exactly fit went over the inline limit by its notice (about
/// 280 B) and `call_content` re-buffered it under a second handle.
pub(super) fn envelope_keys(
    ctx: &ToolContext,
    command: &str,
    timeout_hint: Option<&str>,
) -> serde_json::Map<String, Value> {
    let mut keys = serde_json::Map::new();
    // A truncation notice when the command read a buffer that holds only a PREFIX of what was
    // captured. This is the half that closes the observable: the in-buffer sentinel is visible to
    // `tail`/`wc`/a slice, but a `grep -c` over the missing tail returns `0` and shows the caller
    // nothing at all, and `0` is byte-identical to genuinely absent. Reported as a field rather
    // than injected into stdout, because a count or a hash is a value the caller will parse, and
    // prepending prose to it corrupts the thing they asked for.
    //
    // BUG docs/issues/archive/2026-08-27-unfiltered-output-lines-counts-the-source-not-the-buffer.md
    let truncation_notices = ctx.output_buffer.truncation_notices_in(command);
    if !truncation_notices.is_empty() {
        keys.insert("buffer_truncated".into(), json!(truncation_notices));
    }
    // Background job state travels in the ENVELOPE, and it has to.
    //
    // A `@bg_*` handle is resolved by textual substitution into the shell command, so it can only
    // ever expand to a FILENAME: the channel cannot carry a status, and the exit code the shell
    // hands back belongs to the reader (`tail`, `cat`) rather than to the job. That is the whole
    // reason a backgrounded failure read as success: the caller asked `tail` how it went.
    // Attaching state here is what makes the supervisor's observation reachable; without it the
    // job record would be written and never read. Built AFTER the command ran (the gate's copy is
    // built in `run_command_inner` once the child exited), so it reports the state the read saw.
    //
    // docs/issues/archive/2026-09-13-background-command-loses-terminal-status.md
    let job_states = ctx.output_buffer.job_states_in(command);
    if !job_states.is_empty() {
        keys.insert(
            "jobs".into(),
            json!(job_states
                .iter()
                .take(JOBS_LISTED_MAX)
                .map(|(id, state, cmd, unfiltered)| {
                    let mut job = json!({
                        "handle": id,
                        "state": state.summary(),
                        "command": clip_job_command(cmd),
                    });
                    // The producer's stream of a background pipe, once the job has ended.
                    if let Some(handle) = unfiltered {
                        job["unfiltered_output"] = json!(handle);
                    }
                    job
                })
                .collect::<Vec<_>>()),
        );
        if let Some(note) = jobs_not_listed(&job_states) {
            keys.insert("jobs_not_listed".into(), json!(note));
        }
    }
    // Said when the timeout parameter was auto-corrected.
    if let Some(hint) = timeout_hint {
        keys.insert("timeout_hint".into(), json!(hint));
    }
    keys
}

/// Extract a u64 from a JSON value that may be a Number or a numeric String.
fn get_timeout_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse::<u64>().ok(),
        _ => None,
    }
}

/// A client that cuts an MCP tool call after a fixed time, whatever `timeout_secs` says: the call
/// fails with no exit code and no output, while the command may keep running.
struct ClientCut {
    /// A part of `clientInfo.name`, in lower case.
    client: &'static str,
    cut_secs: u64,
    /// The most a foreground call may ask for. The rest of the time goes to startup, the 5 s a
    /// filtered pipe may add, and the reply.
    // cap-class: NOT_A_CAP — bounds the `timeout_secs` such a client may ask of a foreground call; a call over it is refused whole with a hint (`run_in_background`), so no result is cut and nothing is presented as complete
    limit_secs: u64,
}

const CLIENT_CUTS: &[ClientCut] = &[
    // `codex-mcp-client`, measured 2026-12-21: `timeout_secs=450` failed at about 300 s.
    ClientCut {
        client: "codex",
        cut_secs: 300,
        limit_secs: 250,
    },
    // `antigravity-client`, read in its transcripts 2026-12-25: "timed out after 3m0s: context
    // deadline exceeded". Calls with `timeout_secs=170` came back.
    ClientCut {
        client: "antigravity",
        cut_secs: 180,
        limit_secs: 170,
    },
];

fn client_cut(name: Option<&str>) -> Option<&'static ClientCut> {
    let name = name?.to_lowercase();
    CLIENT_CUTS.iter().find(|c| name.contains(c.client))
}

/// The refusal for a foreground call that the client would cut, or `None` when the call may run.
/// Nothing has run when it answers, so the agent pays one short call instead of the whole wait.
fn foreground_cut_refusal(
    client_name: Option<&str>,
    timeout_secs: u64,
    run_in_background: bool,
) -> Option<crate::error::RecoverableError> {
    let ClientCut {
        cut_secs,
        limit_secs,
        ..
    } = client_cut(client_name)?;
    if run_in_background || timeout_secs <= *limit_secs {
        return None;
    }
    Some(crate::error::RecoverableError::with_hint(
        format!(
            "not run: this client cuts a tool call at {cut_secs} s, so a foreground call with \
             timeout_secs={timeout_secs} cannot return."
        ),
        format!(
            "Repeat it with run_in_background=true: the job returns a @bg_* handle at once and \
             keeps running; read it with run_command(\"tail -50 @bg_xxxx\"). Or lower \
             timeout_secs to {limit_secs} or less if the command is short."
        ),
    ))
}

/// The limit of a foreground call that names none. The texts that quote it are pinned to it by
/// `the_default_timeout_is_the_same_in_the_schema_the_text_and_the_parser`.
const DEFAULT_TIMEOUT_SECS: u64 = 60;

/// Parse the timeout from run_command input with leniency for:
/// - wrong key name (`timeout` instead of `timeout_secs`)
/// - millisecond values passed as `timeout_secs` (value > 86_400)
///
/// Returns `(resolved_seconds, optional_hint_for_agent)`.
fn parse_timeout_input(input: &Value) -> (u64, Option<String>) {
    // Canonical key: timeout_secs
    if let Some(v) = get_timeout_u64(&input["timeout_secs"]) {
        if v == 0 {
            return (
                DEFAULT_TIMEOUT_SECS,
                Some(format!(
                    "timeout_secs: 0 is invalid — using default of {DEFAULT_TIMEOUT_SECS}s."
                )),
            );
        }
        if v > 86_400 {
            let converted = v / 1_000;
            return (
                converted,
                Some(format!(
                    "timeout_secs: {v} looks like milliseconds — converted to {converted}s. \
                     Use timeout_secs with a value in seconds."
                )),
            );
        }
        return (v, None);
    }

    // Fallback: wrong key name `timeout`
    if let Some(v) = get_timeout_u64(&input["timeout"]) {
        if v == 0 {
            return (
                DEFAULT_TIMEOUT_SECS,
                Some(format!(
                    "Unknown parameter 'timeout' — use timeout_secs. \
                     Value 0 is invalid, using default of {DEFAULT_TIMEOUT_SECS}s."
                )),
            );
        }
        if v >= 1_000 {
            let converted = v / 1_000;
            return (
                converted,
                Some(format!(
                    "Unknown parameter 'timeout' — use timeout_secs. \
                     Converted {v}ms → {converted}s."
                )),
            );
        }
        // v < 1000 → already seconds
        return (
            v,
            Some(format!(
                "Unknown parameter 'timeout' — use timeout_secs. \
                 Interpreted {v} as seconds."
            )),
        );
    }

    // Neither key present
    (DEFAULT_TIMEOUT_SECS, None)
}

/// The terminal filters, as `detect_terminal_filter` knows them. Only worded into the foreground
/// refusal below; `pipe_refusal_names_every_terminal_filter_the_capture_knows` keeps the two in step.
const TERMINAL_FILTER_NAMES: &str =
    "grep, egrep, fgrep, rg, head, tail, sed, awk, cut, wc, sort, uniq, tr";

/// Whether the unfiltered-output capture can serve `command`: asked of the SAME function the tee
/// splice asks (`inject_tee_in`: `tee_splice_point`), so a command this calls capturable is one
/// `inject_tee_in` splices, except in one case: when the capture's temp file cannot be created
/// (a full or unwritable temp directory) the splice is skipped on purpose, the command runs
/// un-teed, and the response says so in `unfiltered_output_skipped`. That is a best-effort failure,
/// not a refusal, so a command the refusal let through can still run with no capture then. In the
/// other direction (`buffer_only` needs a buffer ref in the text, which `tee_splice_point` rejects)
/// the two cannot disagree.
pub(crate) fn capture_can_serve(command: &str) -> bool {
    crate::tools::command_summary::tee_splice_point(command).is_some()
}

/// The IL-3 refusal for `command`, or `None` when it is allowed to run. The ONE place that decides
/// it, so `RunCommand::call` and the pager hints (`output::can_append_stage`) agree. One rule for a
/// foreground and a background run, because both get the same capture (`inject_tee_in`).
///
/// Refused only when `detect_il3_violation` fires AND the capture cannot be spliced into the
/// command (`capture_can_serve`, which asks the tee's own `tee_splice_point`). A command
/// it serves runs through the capture and keeps the producer's stream, up to 4 MiB, as
/// `unfiltered_output`, so there is nothing to refuse. One it does not serve runs untouched, with
/// no capture, so the trimmer's loss would be real and the refusal stands. That is every command
/// whose last stage is not a terminal filter, or whose first top-level pipe is followed by a
/// `;` / `&&` / `||` list or a newline, a comment, a heredoc, `$(` or a backtick, or whose pipe is
/// nested in a group or substitution, or is `|&`, or that names a buffer ref, or whose splice the
/// shell does not parse.
pub(super) fn pipe_refusal(command: &str) -> Option<String> {
    let (segment, lead) = crate::util::path_security::il3_offender(command)?;
    if capture_can_serve(command) {
        return None;
    }
    Some(format!(
        "IL3 violation — piped `{segment}` to a log-trimmer, and the capture cannot be spliced into \
         this command. BLOCKED.\n\n\
         A pipe keeps the stream of its first command (up to 4 MiB) as `unfiltered_output` \
         only when its LAST stage is a terminal filter ({TERMINAL_FILTER_NAMES}) and the first \
         top-level pipe is followed by nothing but the rest of that one pipeline. The capture is not \
         kept when that pipe is followed by a `;`, `&&` or `||` list, a newline, a comment, a heredoc, \
         `$(` or a backtick; when the pipe sits inside a group, `$(...)` or `<(...)`; when it is `|&`; \
         when the command names a buffer (@cmd_*, @bg_*, @file_*, @tool_*, @ack_*); or when the \
         spliced command would not parse. Here what the trimmer drops is gone. Either:\n  \
         (a) rewrite it as one plain pipeline ending in its filter: the stream of the first command \
         is then kept as `unfiltered_output`\n  \
         (b) run_command(\"{lead}\") bare, then query the @cmd_* buffer: grep PATTERN @cmd_xxx"
    ))
}

#[async_trait::async_trait]
impl Tool for RunCommand {
    fn name(&self) -> &str {
        "run_command"
    }

    /// `timeout` is answered by name (`timeout_hint`: "Interpreted N as seconds"), so the
    /// generic "not applied" note would contradict it.
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["timeout"]
    }

    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        Some("progressive-disclosure")
    }

    fn description(&self) -> &str {
        "Run a shell command in the project root. Large output → @cmd_* refs."
    }

    fn long_docs(&self) -> Option<&str> {
        Some(
            "## Output buffering\n\
             \n\
             Short output (< 50 lines) is returned inline.\n\
             Long output is stored as `@cmd_xxxx` and a smart summary is returned.\n\
             Query the buffer in a follow-up: `run_command(\"grep FAILED @cmd_xxxx\")`.\n\
             A foreground `cmd | grep/head/tail…` (last stage a terminal filter, no `;`/`&&`/`||` \
             list after the first pipe) returns the filtered result plus `unfiltered_output`, a \
             handle to `cmd`'s stdout (up to 4 MiB); `exit_code` is the filter's and \
             `producer_exit_code` is `cmd`'s. Under `CODESCOUT_GUARDS=strict`, a pipe from an \
             unbounded command into a trimmer that the capture cannot serve is refused: run it \
             bare and query the `@cmd_*` buffer. The default mode runs such a pipe untouched. A \
             pipe under `run_in_background` gets the same capture: its log holds the filter's \
             output, and the job's `jobs` entry and record name `unfiltered_output` once it ends; \
             a capture its filter cut short ends in the truncation marker.\n\
             With `[concept_search]` enabled, a `grep`/`rg` command whose pattern reads as a \
             concept also gets `search_by_description` hits in a second block.\n\
             \n\
             ## Key parameters\n\
             \n\
             - `command`: shell command string. May reference `@cmd_*` buffer refs.\n\
             - `cwd`: subdirectory relative to project root.\n\
             - `timeout_secs`: default 60; raise for long builds.\n\
             - `run_in_background=true`: detach and return immediately.\n\
             - `effect`: `\"read\"` or `\"write\"` (default) — what the command does to files. \
             Recorded in telemetry so reads and writes are separable; it takes no lock. A call \
             declared `read` is checked afterwards for a changed working tree (recorded, never \
             enforced) and skips live-overlay edit tracking for peers, so declare `read` only for \
             commands that do not write.\n\
             - `acknowledge_risk=true`: bypass the dangerous-command gate (use the `@ack_*` \
             handle from the rejection response instead).\n\
             \n\
             ## Dangerous commands\n\
             \n\
             Under `CODESCOUT_GUARDS=strict`, commands matching destructive patterns (rm -rf, dd, \
             mkfs, …) are blocked; the default `permissive` runs them. Patterns in \
             `security.shell_dangerous_patterns` apply in both modes, but not under \
             `profile = \"root\"`, which disables the whole check.\n\
             The rejection response contains an `@ack_*` handle — pass it as `acknowledge_risk` \
             to proceed after the user confirms.\n\
             \n\
             ## Tips\n\
             \n\
             - `cargo test` → buffer ref → `grep FAILED @cmd_xxx` to find failures.\n\
             - `cargo build` → buffer ref → `grep error @cmd_xxx` to find errors.\n\
             - Add trusted commands to `shell_allow_always` in `project.toml [security]`.",
        )
    }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {
                    "type": "string",
                    "description": "Shell command. May reference @cmd_* buffers (e.g. grep FAILED @cmd_abc)."
                },
                "timeout_secs": { "type": "integer", "default": DEFAULT_TIMEOUT_SECS, "description": "Max seconds (a filtered pipe may take 5 s more). A client may cut a foreground call earlier (agy: 180 s, Codex: 300 s): for longer work use run_in_background." },
                "cwd": { "type": "string", "description": "Subdirectory of project root." },
                "acknowledge_risk": { "type": "boolean", "description": "Bypass dangerous-command check. Prefer @ack_* handle from the rejection." },
                "run_in_background": { "type": "boolean", "description": "Detach, return immediately. For long-running or `&` commands." },
                "effect": { "type": "string", "enum": ["read", "write"], "default": "write", "description": "Effect on files. Takes no lock; `read` records telemetry and skips live-overlay edit tracking for peers." }
            }
        })
    }

    /// **Deliberately `false` for every input, including `effect: "write"` — an operator
    /// ruling (2026-09-24), not an omission.** `run_command` was the one tool with no
    /// override, and the natural repair is to return the declared effect. It was measured and
    /// rejected: the server holds the cross-process write lock for the WHOLE call and refuses
    /// waiters after `write_lock_timeout_secs` (5), while `run_command`'s p95 is 43 s — so a
    /// default-write lock turns one session's foreground `cargo test` into every peer's
    /// refused edits. The declared effect is recorded instead ([`declared_effect`], usage.db
    /// `effect_class`); shell writes stay unserialized against the edit tools, exactly as
    /// before. Pinned by `run_command_never_takes_the_write_lock_whatever_it_declares`.
    /// docs/issues/archive/2026-09-20-run-command-never-overrides-is-write.md
    fn is_write(&self, _input: &Value) -> bool {
        false
    }

    /// A `grep`/`rg` command is a concept-search candidate; a background job records nothing
    /// (its output is not read back by this call).
    fn concept_event(
        &self,
        input: &Value,
        root: Option<&std::path::Path>,
    ) -> Option<crate::concept_search::Pending> {
        if crate::tools::core::parse_bool_param(&input["run_in_background"]) {
            return None;
        }
        crate::concept_search::pending_from_command(input.get("command")?.as_str()?, root)
    }

    /// The project source files the command's shell readers read (`cat`, `sed`, `head`, …), so a
    /// shell read gets what a `read_file` of the file gets: the box entries and documents that rest
    /// on it (docs/superpowers/specs/2026-12-14-shell-source-reads-deliver-anchored-context-design.md).
    /// The shell starts where `cwd` puts it. At most [`SHELL_READ_FILES_DELIVERED`] files, in
    /// command order; the rest arrive on the next call that names them.
    fn named_files(&self, input: &Value, root: Option<&std::path::Path>) -> Vec<String> {
        let (Some(command), Some(root)) = (input.get("command").and_then(Value::as_str), root)
        else {
            return Vec::new();
        };
        let start = match input.get("cwd").and_then(Value::as_str) {
            // The call refuses a `cwd` that leaves the root; there is nothing to deliver for it.
            Some(sub)
                if std::path::Path::new(sub)
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir)) =>
            {
                return Vec::new();
            }
            Some(sub) => root.join(sub),
            None => root.to_path_buf(),
        };
        crate::util::path_security::project_source_reads(command, root, &start)
            .into_iter()
            .take(SHELL_READ_FILES_DELIVERED)
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        // Takes a pre-command snapshot when either:
        // - the call declared `read` (to record `observed_changed` telemetry), or
        // - the call is a foreground non-read command with a session id (to record newly changed
        //   working-tree paths in `overlay_edit`).
        // Buffer queries, background commands, and anonymous write calls pay nothing.
        let observation = observe::begin(&input, ctx).await;
        // An `async` block, so the body's early `return`s leave the BLOCK and the
        // observation below still runs for every outcome that reaches it.
        let result: anyhow::Result<Value> = async {
            use super::output_buffer::OutputBuffer;

            let command = super::require_str_param(&input, "command")?;
            if crate::usage::declared_effect(&input).is_none() {
                return Err(crate::error::RecoverableError::with_hint(
                format!("unknown `effect`: {}", input["effect"]),
                "`effect` is \"read\" or \"write\" (the default when omitted). It takes no lock; \
                 `read` records telemetry and skips live-overlay edit tracking for peers, so \
                 declare what the command does to files.",
            )
            .into());
            }
            let (timeout_secs, timeout_hint) = parse_timeout_input(&input);
            let acknowledge_risk = parse_bool_param(&input["acknowledge_risk"]);
            let run_in_background = parse_bool_param(&input["run_in_background"]);
            // A detached job applies no timeout: its supervisor waits on the child with no deadline.
            // A hint on how `timeout_secs` was read would name a duration nothing used.
            let timeout_hint = timeout_hint.filter(|_| !run_in_background);
            if let Some(refusal) = foreground_cut_refusal(
                ctx.client_name().as_deref(),
                timeout_secs,
                run_in_background,
            ) {
                return Err(refusal.into());
            }
            let interactive = parse_bool_param(&input["interactive"]);
            let cwd_param = input["cwd"].as_str();
            let root = ctx
                .agent
                .require_project_root_for(ctx.workspace_override.as_deref())
                .await?;
            let security = ctx
                .agent
                .security_config_for(ctx.workspace_override.as_deref())
                .await;

            // --- Interactive mode: elicitation-driven stdin loop ---
            if interactive {
                return run_command_interactive(
                    command,
                    cwd_param,
                    timeout_secs,
                    &root,
                    &security,
                    ctx,
                )
                .await;
            }

            // --- Early dispatch: @ack_* handle ---
            if looks_like_ack_handle(command) {
                let stored = ctx.output_buffer.get_dangerous(command).ok_or_else(|| {
                    crate::error::RecoverableError::with_hint(
                        "ack handle expired or unknown",
                        format!(
                            "{}Re-run the original command to get a fresh handle.",
                            ctx.output_buffer.before_swap(command).unwrap_or_default()
                        ),
                    )
                })?;
                return run_command_inner(
                    &stored.command,
                    &stored.command,
                    stored.timeout_secs,
                    true, // acknowledge_risk
                    stored.cwd.as_deref(),
                    false, // buffer_only
                    stored.run_in_background,
                    &root,
                    &security,
                    ctx,
                    &Default::default(), // an ack replays a stored command, not this input
                )
                .await;
            }

            // --- Step 1: Resolve @cmd_ buffer references ---
            // IL3 gate runs BEFORE resolve_refs so buffer refs are still visible —
            // `grep PATTERN @cmd_xxx | sort` is allowed (buffer-op). `pipe_refusal` decides the
            // rest, one rule for a foreground and a background run: a pipe is refused when the detector fires AND the capture cannot be spliced
            // into it: last stage not a terminal filter, a list/comment/heredoc/`$(` after the
            // first pipe, a pipe nested in a group or substitution, `|&`, a buffer ref, or a
            // splice the shell does not parse. Such a command would run with no capture, so what
            // its trimmer drops would be lost. Every other pipe is run through a
            // capture that keeps the first command's stream, up to 4 MiB (`unfiltered_output`).
            // `Permissive` skips this gate like the two friction gates (operator ruling
            // 2026-11-22): the pipe then runs untouched, and what its trimmer drops is lost.
            if security.guard_mode == crate::util::path_security::GuardMode::Strict {
                if let Some(hint) = pipe_refusal(command) {
                    return Err(crate::error::RecoverableError::new(hint).into());
                }
            }
            let (resolved_command, temp_files, buffer_only, refreshed_handles) =
                ctx.output_buffer.resolve_refs(command)?;

            // Helper: run inner logic then always clean up temp files.
            let notes = inner::CallNotes {
                timeout_hint: timeout_hint.clone(),
                // Said when any @file_* handle was auto-refreshed. Passed IN, not prepended
                // afterwards: it goes into `stdout`, and the inline-or-summary gate has to price it.
                stdout_prefix: refreshed_handles
                    .iter()
                    .map(|id| {
                        format!("↻ {id} refreshed from disk (file changed since last read)\n")
                    })
                    .collect(),
            };
            let mut result = run_command_inner(
                command,
                &resolved_command,
                timeout_secs,
                acknowledge_risk,
                cwd_param,
                buffer_only,
                run_in_background,
                &root,
                &security,
                ctx,
                &notes,
            )
            .await;

            OutputBuffer::cleanup_temp_files(&temp_files);

            // The envelope keys (`envelope_keys`) on every response shape. A response built by
            // `handle_successful_output_with` already carries them, because its inline-or-summary gate
            // MEASURED them: a key that is present is left exactly as measured, so a value computed
            // again here (a job that finished meanwhile) cannot change the size of a response that was
            // judged to fit. The other shapes (background, pending ack, timeout) get them here, and
            // `shed_envelope_to_fit` measures every shape here, with the keys it carries.
            let envelope = envelope_keys(ctx, command, timeout_hint.as_deref());
            if let Ok(Value::Object(obj)) = &mut result {
                for (key, value) in envelope {
                    obj.entry(key).or_insert(value);
                }
                shed_envelope_to_fit(obj);
            }

            result
        }
        .await;

        // Only a call that returned `Ok` ran a command to the end of its call; an `Err`
        // (refused, malformed, failed to spawn) records no observation rather than "unchanged".
        // So does a command HELD for acknowledgement: it is `Ok` but ran nothing, and its
        // replay is what gets observed.
        if let (Some(observation), Ok(value)) = (observation, &result) {
            if value.get("pending_ack").is_none() {
                observation.finish().await;
            }
        }
        result
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        Some(format_run_command(result))
    }

    /// Hidden from `list_tools` when `security.shell_command_mode = "disabled"`.
    ///
    /// Purely an exposure trim — it saves the agent this tool's description and
    /// schema, and stops it reaching for a door that is bolted. The refusal in
    /// `run_command_inner` (step 3) is the enforcement, and it stays: this gate
    /// reads the SESSION-DEFAULT project, while `call` reads the
    /// `workspace`-pinned one, so a pinned call into a shell-disabled project
    /// never passes through here at all. See `Availability::RequiresShell`.
    ///
    /// Note the side effect of hiding rather than merely refusing: `run_command`
    /// is the only door to `@cmd_*` buffers, so an agent that cannot see the
    /// tool also cannot query one. That falls out of the choice to hide rather
    /// than from the `buffer_only` bypass inside `call`, which still exempts
    /// buffer queries from the refusal itself.
    fn availability(&self, _caps: &crate::tools::ToolCapabilities) -> crate::tools::Availability {
        crate::tools::Availability::RequiresShell
    }
}

#[cfg(test)]
mod tests;

/// #56 lives here rather than in `tests.rs` on purpose: that file carries a live peer's
/// uncommitted work, and a path commit takes the whole working-tree file.
#[cfg(test)]
mod effect_tests {
    use super::*;
    use crate::tools::Tool;

    async fn ctx() -> (tempfile::TempDir, ToolContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        (
            dir,
            ToolContext {
                agent,
                lsp: crate::lsp::LspManager::new_arc(),
                output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(
                    20,
                )),
                progress: None,
                peer: None,
                section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                    crate::tools::section_coverage::SectionCoverage::new(),
                )),
                guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                    Default::default(),
                )),
                workspace_override: None,
            },
        )
    }

    /// An `effect` outside the two classes is refused before anything runs, naming both valid
    /// values — silently treating `"delete"` as a write would record a class nobody declared.
    /// Load-bearing: `echo` succeeds when the refusal is missing, so a pass here cannot be the
    /// command failing for some other reason.
    #[tokio::test]
    async fn run_command_refuses_an_effect_it_does_not_know() {
        let (_dir, ctx) = ctx().await;
        let err = RunCommand
            .call(json!({"command": "echo hi", "effect": "delete"}), &ctx)
            .await
            .expect_err("an unknown effect must be refused, not run");
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("recoverable, so sibling calls survive");
        let text = format!("{} {}", rec.message, rec.hint().unwrap_or_default());
        assert!(
            text.contains("\"read\"") && text.contains("\"write\""),
            "must name both valid values: {text}"
        );
    }
}

/// The concept-search path of a `grep`/`rg` command. A file of its own for the reason
/// `effect_tests` gives.
#[cfg(all(test, unix))]
#[path = "concept_tests.rs"]
mod concept_tests;
