---
kind: entry
status: accepted
title: 'A subagent is a principal: its identity is the session id plus the agent id, stamped on each call'
anchors:
- src/tools/session_key.rs#principal_from_arguments sha256:f828da024ee55c58107caefb609895a102a3f6b6ef1b01e0b2c313d6ea36697b
- src/tools/session_key.rs#PRINCIPAL_ARG_KEY sha256:5fce871f574332cfa32ddc5dbe1af46466b09a9cf8e88bf71b4fa11d7f26bf51
- src/tools/guide_ledger.rs#GuideLedger/seed_inherited sha256:e72d4f2dbba5a4ad495b7ec6cc49ab7b76a4096bde1f60aa162379abbb796886
- src/server.rs#CodeScoutServer/poll_guide_rearm sha256:4f351d7e7774de97f648286e05fec44b8ca787d81515acc9847c51896c435856
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
source: migrated from docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md on 2026-11-23
status_since: 2026-11-23
---

**Decision:** The principal of a tool call is the pair `(session_id, agent_id)`: the companion plugin's `PreToolUse` hook stamps it into the call's arguments under the key `dev.codescout.mcp/agentId`, the server takes that key out at the one site every call passes before any tool reads its input, and a call with no stamp is the session's own parent.

**Scope:** The guide ledger and the other per-principal state the server keys on that pair, for codescout calls from Claude Code with the companion plugin installed. Not covered: a client without the companion, and any non-Claude client, which keep the session grain; a subagent in auto permission mode, which the hook does not stamp since 2026-11-17, so it shares its parent's guide ledger again (about 2 guide re-deliveries per dispatch); a codescout server registered under a name other than `codescout`, unless `CS_PRINCIPAL_STAMP_SERVER` names it; nested dispatch, measured only in part; a subagent that itself compacts, not measured; briefing a fresh principal with what its parent holds, which is another design.

**Context:** Decided 2026-09-14. Several engines deliver guidance into one context window and stamp one `GuideLedger`, keyed by `CLAUDE_CODE_SESSION_ID`. A subagent shares its parent's session id, process, connection and `clientInfo`, so the ledger tracked a per-context-window property ("has this window seen these bytes?") on a key that could not tell a parent from its children. Seven archived bugs across the guide ledger, workspace activation and provenance had that cause. `guide_rearm` (a `SubagentStart` re-arm) already kept subagents from starving, measured end to end that day; it is a broadcast reset with no identity, so it can neither restore a principal's own state nor tell two concurrent subagents apart. A capture of raw `PreToolUse` payloads (10 calls, 4 subagents, 1 parent, 1 concurrent peer) showed: a subagent's payload carries `agent_id` and `agent_type`, a parent's carries neither; `agent_id` is stable per agent and correctly attributed under interleaving; `session_id`, `prompt_id` and `transcript_path` are identical between parent and subagent; `parent_tool_use_id` is absent. With the stamp, from a verified-silent baseline, one dispatch cost the parent 0 guide re-deliveries against 2 without it, and two concurrent dispatches also 0, with a positive control (`context-injection-session-log:W-3`). The dependency on the companion was accepted as a product decision on 2026-09-14. The key holds `.` and `/`, which no Rust identifier can contain, so it cannot collide with a real field. The strip is hygiene, not an outage guard: measured on 2026-09-14, an unknown top-level key is silently ignored at the live tool surface.

**What no longer holds:** The 2026-09-14 text said that a call with `agent_type == "fork"` is aliased to the session parent; that was not built (2026-11-04 amendment). It also named `call_tool_inner` as the strip site; the strip is in `dispatch_tool_call`, which `call_tool_inner` calls for every tool call.

**Alternatives considered:**
- An upstream conversation key in `params._meta`. Correct and free at runtime, and its reader ships inert (`CONVERSATION_META_KEYS`); lost as the sole plan, because its timeline is open-ended.
- A principal field on the post-call context, added before any producer. Lost earlier that day as a one-implementor abstraction; reinstated by this decision, because the condition of the rejection (no producer) became false.
- A bracket-scoped ledger with a concurrency detector over `SubagentStart`/`SubagentStop`. Fully specified, then withdrawn: concurrency is solved on the wire, because `agent_id` is on every call.
- The tool-use id as the identity. Lost: a per-call key re-arms every topic on every call, the over-delivery the ledger exists to stop.
- `transcript_path` or `prompt_id`. Lost on measurement: identical between parent and subagent.
- `agent_id` alone. Lost: it conflates two sessions' parents, which both present as "no agent id" (`context-injection-session-log:W-2`).

**Consequences:** Now easier: the guide-ledger bugs are addressed at their shared cause; concurrent subagents need no special handling; a later per-call identity source lands on the same field. Now harder: the server is not correct standalone for this behaviour, and a deployment without the companion gets the coarse session grain; two spellings of one key live in two repositories, and drift is silent in the worst direction (the server ignores an unknown key, so a typo costs the feature and reds nothing); the hook test `key-matches-server` checks the Rust constant only where both checkouts exist and skips in CI, and the server test pins only its own side; auto mode trades the stamp away, because a rewritten input voids the auto-mode review.

**Change scenarios absorbed:** A fresh subagent asking for a guide its parent already holds; a parent starved or flooded by its subagent's fetches; two subagents dispatched at once; a workspace activation flipped process-wide by a child.

**Revisit-when:** A client populates a conversation-scoped key in `params._meta` (then the plugin dependency can go). Nested dispatch becomes common enough that `agent_id` may not be unique per session. `agent_type` gains a value whose context inheritance is not `fork`-like. Auto mode stops voiding its review for a rewritten input.

**Evidence:** As of 2026-11-23:
- `src/tools/session_key.rs:177`: `PRINCIPAL_ARG_KEY = "dev.codescout.mcp/agentId"`; `:205-209` (`principal_from_arguments`): removes the key whenever present and returns `None` for a non-string or blank value; `:518-524` (`the_principal_key_is_the_literal_the_companion_hook_stamps`) pins the literal.
- `src/server.rs:1866` (`dispatch_tool_call`): `principal_from_arguments(&mut input)` before anything else reads `input`; `call_tool_inner` calls `dispatch_tool_call` at `:1752`.
- `src/server.rs:1540-1554` (`poll_guide_rearm`): a fork's re-arm request seeds its ledger through `seed_inherited`; `src/tools/guide_ledger.rs:483-495` (`GuideLedger::seed_inherited`) seeds only an empty ledger.
- `claude-plugins:codescout-companion/hooks/principal-stamp.mjs` at `d32c1f6`: `KEY` at `:44`; only the server named `codescout` (or `CS_PRINCIPAL_STAMP_SERVER`) is stamped (`:62`); no `agent_id` means no stamp (`:70`); auto mode stamps nothing (`:86`); the stamp is `<session_id>/<agent_id>` (`:93`); `agent_type` is never read.

**Confidence basis:** High on the identity and the wire facts: each was measured with an attribution control independent of the field under test. High on the parent's benefit, measured for one and two concurrent dispatches. Not measured: nested dispatch as a whole, and a subagent's own compaction.

## Amendments

**2026-11-04: a fork is its own principal, seeded with what it inherited.** The shipped mechanism reaches the goal of the fork rule (a fork is not re-served what it inherited) by another route. `principal-stamp.mjs` never reads `agent_type`, so a fork is stamped and served as its own principal. The companion's `SubagentStart` hook writes a request naming the parent's topics, and the server seeds the fork's empty ledger with them (`seed_inherited`, `be0597564`, 2026-10-16; bug `975ebfd99fc8b060`, fixed). The fork holds the parent's marks at its start and its own afterwards, and nothing it does writes the parent's file. Nested forks are partly addressed: companion `3b94e5f` (2026-10-16) skips the seed when the dispatcher may itself be a subagent. Found in the `context-injection-session-log:F-19` audit.

**2026-11-05: resume and parent compaction keep `agent_id`.** On headless Claude Code 2.1.318, `agent_id` was the same across a `SendMessage` resume and across a parent `/compact`; live, the resumed subagent's first delivery carried the re-arm cause `subagent_rearm`. A subagent that itself compacts is still unmeasured.

**2026-11-17: auto mode is not stamped.** Claude Code 2.1.326 can review a call server-side as the model wrote it, and any `updatedInput` voids that review; on accounts without the local-classifier fallback the call was refused, and every retry too. The hook therefore stamps nothing when the payload's `permission_mode` is `auto` (`principal-stamp.mjs:86`), and in that mode a subagent shares its parent's guide ledger. The decision stands for every other mode.
