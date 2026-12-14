---
kind: entry
status: in-force
title: 'Claude Code → stdio MCP: Session/conversation lifecycle vs. MCP subprocess respawn (guide-ledger Phase B, 2026-08-18)'
anchors:
- src/server.rs sha256:330f04a50ad43ea3eee09392f097c09d690044669f6323db792ab72b97fbe6f5
- src/tools/rendezvous.rs sha256:2aa88a353e39a2af59be275bc715d3892ec695c53db806ba82d8e6e79599ca64
- src/tools/guide_rearm.rs sha256:483c913669088bc5efff8a290cab9e1cc12918d2d1db8a9aeb3079ea16a1bc95
- src/session_key.rs sha256:6045a4554fe88d0501ef5b4f520bfb25b90a993ee871dec4d06c4c57af0d4c43
- docs/issues/archive/2026-08-18-clear-leaves-mcp-session-id-stale.md sha256:fb0a896cd643f9634458898ae5f5a91de61049b60a8e2dadf04b0611935aaf6e
- docs/superpowers/specs/2026-08-18-guide-ledger-session-identity-design.md sha256:52ec5cd681596af8050d4fbe49448cc55531ccce45af8974da5d5d38a4b327dd
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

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

**Part of:** [[claude-code-stdio-mcp-server-environment]]

### Reaffirmed

2026-12-14: Re-checked 2026-12-14: session_change_rearms_everything, a_tool_call_polls_the_rendezvous_and_re_arms and poll_guide_rearm exist in src/server.rs; the anchor changed by later commits (a84c98bb4, 0463a3d19) that this entry does not describe.
