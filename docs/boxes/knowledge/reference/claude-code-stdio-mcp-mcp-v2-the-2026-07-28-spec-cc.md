---
kind: entry
status: dropped
title: 'Claude Code → stdio MCP: MCP v2 / the 2026-07-28 spec — CC implements it, codescout does not (2026-08-15)'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

The section above was captured at CC **v2.1.177**. Re-checked against the CC
changelog at **v2.1.233** (this machine: session ran 2.1.227 via `AI_AGENT`,
CLI on disk 2.1.233). What changed:

**MCP shipped a 2026-07-28 specification.** The protocol becomes **stateless**
and gains a formal **extensions framework**. Tasks moved OUT of experimental core
INTO the `io.modelcontextprotocol/tasks` extension: a server may answer
`tools/call` with a **task handle**, and the client drives it with `tasks/get`,
`tasks/update`, `tasks/cancel`. A new **`subscriptions/listen`** stream carries
opted-in server→client change notifications and **replaces the HTTP GET endpoint
plus `resources/subscribe` / `resources/unsubscribe`**; servers may push
`notifications/tasks` on it, each carrying full task state.

**Request-scoped notifications are NOT on that stream.** `notifications/progress`
and `notifications/message` still flow on the response stream of the request they
belong to. Do not read the tasks spec's "MUST NOT ... on the subscriptions/listen
stream" as a blanket ban on progress during a task — it is not, and reading it
that way makes tasks look incompatible with `src/progress.rs` when they are
not.

**Claude Code already speaks MCP v2** — inferred from a bug fix that presupposes
it: 2.1.233 "Fixed MCP v2 connections endlessly reopening the subscriptions/listen
stream". codescout does not: `ServerCapabilities::builder().enable_tools()
.enable_tool_list_changed().enable_resources()` (`get_info` in `src/server.rs`, found by name) declares no `extensions` block. On unix it also adds one
`experimental` capability, `codescout/nativeExecutionFence` (version 2, protocol
`coordinated-checkout-v1`), which is codescout's own and is not an MCP v2 extension (re-verified
2026-11-27, with the test `native_provenance_fence_is_advertised_on_supported_hosts`). rmcp is declared `version = "1.3"`, which is a **caret**
requirement (`>=1.3.0, <2.0.0`), **not a pin** — so "pinned at 1.3.0", as this entry used to
read, is wrong in a way that matters: `cargo update` can move it with no file changing.
**Open, and the gate on any adoption: whether the Rust SDK has shipped
stateless/extensions/tasks support and at what version.** Not yet looked up.

**Client-side backgrounding of slow calls (v2.1.212):** "MCP tool calls running
longer than 2 minutes now move to the background." A **fixed 2-minute client
rule**, independent of the server's own timeout — the call is moved to a CC task
with an id, and the result arrives later as a `<task-notification>`. codescout is
never told and simply keeps running, so a slow tool is already survivable with no
server-side work. Do not confuse this with codescout's own `run_in_background` /
`@bg_*` handles, which are a separate server-side mechanism.

Other MCP-relevant entries 2.1.177 → 2.1.233:

| Version | Entry |
|---|---|
| 2.1.214 | periodic progress heartbeat for long-running tool calls (client UI; NOT MCP `notifications/progress`) |
| 2.1.219 | `mcp_server_errors` added to the headless stream-json init event |
| 2.1.221 | fixed MCP servers from `--mcp-config` not connected before the first turn |
| 2.1.224 | fixed MCP tools connecting mid-turn being deferred for tool search |
| 2.1.232 | fixed MCP connections hanging for the full **30-second connect timeout** |
| 2.1.233 | **"Todo/task-tracking tools (TaskCreate/Get/Update/List, TodoWrite) are no longer available"** |

That last one bites agents that used `TaskCreate`/`TaskUpdate`/`TaskList` for
todo tracking — they vanish on 2.1.233. Whether the background-task controls
(`TaskStop`, `TaskOutput`) survive the removal is **unverified**; the
backgrounding message still names `TaskStop`. Do not assume either way.

**Still unknown: does CC actually SEND `_meta.progressToken`?** codescout builds a
`ProgressReporter` only when it receives one (`call_tool` in `src/server.rs`; `get_progress_token()` is the read) and logs
nothing either way. The live `.codescout/diagnostic-*.log` files are tracing
output, not raw JSON-RPC — their zero hits for `progressToken` are a property of
the view, not evidence about the client (the only `_meta` matches there are
`body_meta` inside response bodies). Settle it with one temporary
`tracing::info!` on the `get_progress_token()` branch + one rebuild + one call.

**On the old crash (BUG-038 / unsolicited `notifications/progress` closing CC's
stdin):** nothing in 2.1.177 → 2.1.233 claims a fix, so treat the client behaviour
as unchanged — absence of a changelog entry is not evidence of a fix. It is moot
for correctness anyway: codescout's side was fixed 2026-06-14
(`docs/issues/archive/2026-06-14-progress-notifications-unsolicited-token.md`),
and emission is now strictly opt-in on a client-supplied token, which is the
correct MCP behaviour regardless of how the client reacts.

**Part of:** [[claude-code-stdio-mcp-server-environment]]

## Closed

Archived 2026-12-14 at the operator's word. A changelog read at Claude Code 2.1.233 (now 2.1.346). The codescout facts in it were re-checked on 2026-12-14 and held (capabilities without an extensions block, rmcp 1.3.0 locked). Its two open questions moved to runtime/residuals, entry 2026-12-14-mcp-v2-does-the-rust-sdk-ship-tasks-and-extensions-and-does.
