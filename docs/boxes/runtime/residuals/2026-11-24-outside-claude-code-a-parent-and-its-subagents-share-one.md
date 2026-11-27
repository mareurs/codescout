---
kind: entry
status: done
title: Outside Claude Code a parent and its subagents share one ledger, so a subagent never sees an anchored entry that its parent already got
closed: 2026-11-27
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-27
---

**What is open.** The anchored-entries engine stamps `anchored:<box>/<key>` in the caller's `GuideLedger`. A subagent has its own ledger only when the companion stamps a principal `<session_id>/<agent_id>`. Without the stamp (another harness) the two share a ledger, and `s2_live_measure.py` counts the missing delivery as a miss.

**Where it came from.** Final review of S2 (E3). `adopt_request_conversation` in `src/server.rs` keys the ledger by the stamped principal.

**What would close it.** Check which harnesses stamp a principal (Codex, OpenCode). Where none does, either accept the limit and say it in the measure's blind spot, or key the ledger by the `_meta` conversation id once a client sends one.

## Closed

Verified at the bytes on 2026-11-27, and one claim of this entry did not hold: `s2_live_measure.py` does not count the missing delivery as a miss. It keys pairs by `(cc_session_id, ifnull(agent_id,''))`, so an unstamped subagent (agent_id NULL) merges into the parent's pair and inherits its delivery. The measure reads high, not low: (a), (c) and (d) are inflated. A synthetic usage.db shows 100% with the subagent unstamped and 50% with it stamped. Codex sends a shared root sessionId and no principal stamp, and the ledger ignores the native root. The stamp is also absent for Claude Code without the companion and in auto mode (`principal-stamp.mjs:86`). The blind spot of the measure entry and the docstring of the script now say this (`7e670f9e8` on the integration branch, merged to `experiments`). The "accept the limit" close condition is met; keying the ledger by a `_meta` conversation id stays unbuilt.
