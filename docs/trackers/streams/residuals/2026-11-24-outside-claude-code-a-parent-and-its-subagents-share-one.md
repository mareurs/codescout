---
kind: entry
status: open
title: Outside Claude Code a parent and its subagents share one ledger, so a subagent never sees an anchored entry that its parent already got
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** The anchored-entries engine stamps `anchored:<box>/<key>` in the caller's `GuideLedger`. A subagent has its own ledger only when the companion stamps a principal `<session_id>/<agent_id>`. Without the stamp (another harness) the two share a ledger, and `s2_live_measure.py` counts the missing delivery as a miss.

**Where it came from.** Final review of S2 (E3). `adopt_request_conversation` in `src/server.rs` keys the ledger by the stamped principal.

**What would close it.** Check which harnesses stamp a principal (Codex, OpenCode). Where none does, either accept the limit and say it in the measure's blind spot, or key the ledger by the `_meta` conversation id once a client sends one.
