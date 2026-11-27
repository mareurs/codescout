# Claude Code → stdio MCP server environment

## MCP client capabilities (cross-checked, not all live-verified)

- **Elicitation** (server→user structured prompt): supported since **v2.1.76**
  — confirmed by two independent sources; rmcp `elicitation` feature already
  enabled in `Cargo.toml` (`Cargo.toml` line 54, verified 2026-11-27). Tension with codescout's progressive-disclosure
  design; adopt only as a CC-gated layer over the existing compact disambiguation
  list, never the primary path.
- **Progress notifications**: ~v2.1.172. **Resources + `list_changed`**,
  **Prompts** as `/mcp__codescout__<name>` slash commands: supported.
  **`alwaysLoad`** MCP config bypasses tool-search deferral (recent).
- **Roots** (client advertises workspace roots): planned only, open issue #57243.
- **Sampling** (server→client LLM): NOT supported client-side.

## MCP v2 / the 2026-07-28 spec — CC implements it, codescout does not (2026-08-15)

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
that way makes tasks look incompatible with `src/tools/progress.rs` when they are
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

## Session/conversation lifecycle vs. MCP subprocess respawn (guide-ledger Phase B, 2026-08-18)

Measured 2026-08-18 while designing the guide-hint ledger's session-identity fix
(`docs/superpowers/specs/2026-08-18-guide-ledger-session-identity-design.md`). The bug this
fixed: `docs/issues/archive/2026-08-18-clear-leaves-mcp-session-id-stale.md`.

### Lifecycle matrix (measured 2026-08-18)

| Event | New session id? | Subprocess respawns? | Key correct? | Evidence |
|---|---|---|---|---|
| `/mcp` reconnect | no | yes | ✅ | 67 processes under one id |
| `/compact` | no | no | ✅ | 71,891-record / 137.5 MB transcript, **1** distinct `session_id` over 12 days |
| `claude --resume <id>` | no | yes | ✅ | 12-day session on a 17h-old client process |
| `--fork-session` | yes | yes | ✅ | `44c01c0f` forked from `28ea039a`; both recorded |
| **`/clear`** | **yes** | **no** | ❌ (pre-fix) | 8 calls, 1 MCP process, 2 conversations, all attributed to the first |

The load-bearing fact: `/clear` is the **only** one of these five events that mints a new
conversation id **without** respawning the stdio MCP subprocess. Every other event either
keeps the id stable or respawns the process (which naturally re-reads env at construction).
A server that resolves `CLAUDE_CODE_SESSION_ID` once at construction is therefore correct
for four of five lifecycle events and silently wrong for the fifth — and wrong in the
*suppression* direction (serves the new conversation under the old id), which is the unsafe
direction for anything gated on "have I already told you this."

### What Phase B changed

Fixed on `experiments` (server-side commits `5bdb7f45`..`feb845aa`; companion hook
`codescout-companion:b8ffa8b`). Summary — full design in the spec above:

- **Session key resolution is now a ranked chain, not a single env read.** Rank 1
  `CODESCOUT_SESSION_ID` (ours, documented as caller-must-ensure-uniqueness-per-conversation)
  → rank 2 known-harness env vars (`CLAUDE_CODE_SESSION_ID` today) → rank 3 a per-request
  `_meta` key (not sent by any client yet, wired for future use) → rank 4 none, which drops
  to the anonymous tier. Ranks 1/2/4 resolve once at construction; rank 3 is checked
  per-request and overrides for that call only.
- **Two tiers**, because the clients differ in kind:
  - **Keyed tier** — a conversation id is obtainable. Ledger persists to
    `$XDG_STATE_HOME/codescout/guide_hints/<sanitize(session)>.json` (map of topic →
    delivery timestamp, replacing the old bare `Vec<String>` shape). Full dedup, re-armed on
    project switch and compaction, **no idle TTL** — the rendezvous (below) is the intended
    mechanism for detecting a conversation change, not a timer.
  - **Anonymous tier** — no identity obtainable (every non-Claude-Code client, or Claude
    Code before the companion hook runs). In-process only, never persisted, topics re-arm
    after a **2-hour idle TTL** (`CODESCOUT_GUIDE_TTL_SECS`). Starvation is the default risk
    here (a long-lived process serving conversation #2 forever under conversation #1's
    ledger), so a short TTL is the correct trade — a spurious re-arm costs one re-injection;
    silence costs every guide for every later conversation. The governing invariant
    throughout: **degrade to re-sending, never to suppressing.**
- **Companion rendezvous closes the `/clear` gap specifically.** MCP `initialize` runs
  *before* Claude Code's `SessionStart` hook, so the server can't get the new id at startup
  — it publishes first, the hook writes second. At construction the server writes
  `$XDG_STATE_HOME/codescout/servers/<pid>.json` = `{pid, ppid, started_at, cwd, session, hook_at, hook_source}`
  (`Entry` in `src/tools/rendezvous.rs`; `hook_at`, `hook_source` and `hook_source_at` are written only by the hook, and `publish` carries them forward from a predecessor slot of the same conversation, so a `/mcp` reconnect keeps them);
  `session-start.mjs` fires on every `source` (including `"clear"`), finds the slot whose
  `ppid` is on its own process ancestry, and stamps the current session id into it. The
  server re-reads its own entry when the file's mtime changes. **Keyed by server pid**,
  deliberately — a per-project file was the 2026-08-16 attribution bug's shape, and two
  concurrent windows on one repo would collide again under it.
  On a detected session change the server re-arms the **whole** ledger (not just the
  project-scoped topic) and switches to the new key — regression-pinned by
  `session_change_rearms_everything` (`src/server.rs`). The poll runs **before** the ledger
  is consulted on each tool call, so the re-arm takes effect on the *same* response, not one
  call late — pinned by `a_tool_call_polls_the_rendezvous_and_re_arms` (`src/server.rs`).
- **A dispatched subagent shares its parent's session id**, so the ledger cannot tell it from
  the parent. A second, per-agent companion signal covers that: the `SubagentStart` hook drops
  `$XDG_STATE_HOME/codescout/guide_rearm/<server_pid>-<hash(agent_id)>.json`, and
  `GuideRearmInbox` (`src/tools/guide_rearm.rs`, `poll_guide_rearm` in `src/server.rs`) consumes
  a request only on a call stamped with that same `agent_id` (the spec's § 9 says any call
  polls first; the code is stricter) and then `re_arm()`s the named topics on that principal's
  ledger (a `fork` request instead seeds them as already delivered).
- **The server is fully correct without the hook.** No companion installed → the key never
  refreshes → the anonymous-tier idle TTL is what eventually catches a `/clear`, one interval
  late instead of immediately. This is the Agent-Agnostic Design contract in practice:
  Claude-Code-specific enforcement is additive, and its absence degrades gracefully rather
  than breaking other harnesses.

## `settings.json` `env` overrides the inherited environment (measured 2026-08-27)

Claude Code resolves environment variables it cares about — `ANTHROPIC_BASE_URL`
among them — with this precedence:

    CLI --settings env  >  profile settings.json env  >  inherited shell env

**A profile's `env` block silently wins over an export.** No warning, no log line;
the run succeeds and goes wherever settings said.

Measured: two `claude -p` runs launched with
`ANTHROPIC_BASE_URL=http://localhost:8099` exported reached `:8082` instead — a
recording shim on 8099 logged zero requests while both runs exited 0. Adding
`--settings '{"env":{"ANTHROPIC_BASE_URL":"http://localhost:8099"}}'` routed on the
first try. Both `~/.claude/settings.json` and `~/.claude-sdd/settings.json` pin the
variable.

**But NOT every profile does, and assuming so is how this fact got misapplied.** Profiles
generated by tooling — `~/.prompt-tdd/profiles/*` — carry `settings.json` = `{}`. With no
`env` block, precedence falls *through* to the inherited environment, so for those an
export **is** the routing mechanism and wins normally. The rule is about **which file the
child reads**, not about exports being useless:

    rich profile  (env block present)  ->  settings wins, export is decorative
    empty profile (no env block)       ->  nothing to win, export governs

So resolve the profile the **child** will use, not the one you are sitting in. A guard that
read the *session's* profile to predict a child running under a generated one shipped in
`prompt-engineering:8ac0d63` and was wrong twice over — wrong file, and it clobbered an
explicit operator export so a round could no longer be redirected. Fixed in `3ef8d4b`,
which lets the export govern and refuses to start if a harness profile ever grows an `env`
block.

**Consequences worth remembering:**

- **`export VAR=… claude …` is not a routing mechanism** for any variable a profile
  pins. Use `--settings '{"env":{…}}'` — the only surface above profile settings.
- **A health check on the exported value validates a URL the client never reads.**
  To check what the child will use, read
  `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json` → `.env.ANTHROPIC_BASE_URL`
  and fall back to the environment. `CLAUDE_CONFIG_DIR` is what selects the profile,
  so resolve through it rather than hardcoding `~/.claude`.
- This is the *opposite* failure from ambient inheritance: it overrules a caller who
  set the variable explicitly and correctly.

Cost when missed: `prompt-engineering:6d7c664` shipped a guard whose whole purpose
was to stop eval runs bypassing Langfuse capture, and it could not fail in that
direction — it curled the value it had just exported. Fixed in
`prompt-engineering:8ac0d63`. See
`prompt-surface-measurement-session-log:F-39` and
`llm-proxy:docs/issues/2026-08-27-no-detection-when-traffic-bypasses-the-proxy.md`.

## The PROFILE decides whether reasoning text is observable (measured 2026-08-27)

Claude Code sends `thinking.display` — or omits it — depending on which profile it runs
under, and that decides whether any reasoning text is recoverable downstream.

Same prompt, same `--output-format json`, same `--model`, same `--strict-mcp-config`, same
26 tools; only `CLAUDE_CONFIG_DIR` changed:

| profile | `thinking` sent | thinking text in Langfuse |
|---|---|---|
| `~/.claude-sdd`, `~/.claude` (rich) | `{"type": "adaptive"}` — no `display` | 212–345 chars |
| `~/.prompt-tdd/profiles/*` (`settings.json` = `{}`) | `{"type": "adaptive", "display": "omitted"}` | **0 chars, signature only** |

Why it matters: `ensure_thinking_display_summarized` in llm-proxy sets
`display: "summarized"` **only when the client omitted it** — it never overrides an
explicit value, by design. So a profile that sends `"omitted"` is unobservable, and no
proxy-side default rescues it.

**Which profile key causes it is unidentified.** `effortLevel` was the obvious candidate —
present in both rich profiles (`xhigh`, `medium`), absent from empty ones, and the beta
header carries `effort-2025-11-24`. Re-running under an empty profile with
`--settings '{"effortLevel":"high"}'` still sent `"omitted"`. **Rejected.** Remaining
candidates are the other rich-profile keys (`tui`, `verbose`, `editorMode`, `autoMode`,
`fileCheckpointingEnabled`, …); bisecting costs one paid run each.

Two consequences worth carrying:

- **Any headless eval that generates a fresh profile is blind to reasoning text** until
  either the proxy force-overrides `display` or the profile gains whatever key enables it.
- **Never generalise a thinking-capture result across profiles.** A manual run in your own
  shell is not a sample of a harness run; that substitution refuted a true hypothesis
  (`prompt-surface-measurement-session-log:F-42`).

Also observed in the same capture: each session issues **two** requests, and the non-agent
one (`n_tools: 0`) sends `thinking: {"type": "disabled"}` outright. Only the agent turn
carries `adaptive`.

See `llm-proxy:docs/issues/2026-08-27-harness-driven-claude-p-logs-empty-thinking.md` and
`llm-proxy:docs/trackers/observability-instruments.md` for the instruments.
