---
kind: entry
status: superseded
title: The decision text of the repo-memories ADR still says once per session for delivery at the edit, but the key is per ledger
closed: 2026-12-21
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-12-21 open -> superseded codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-12-21
---

**What is open.** The ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` says in its decision paragraph (lines about 15 and 26) that the server delivers an entry once per session. The engine delivers once per agent ledger (per session and agent), and the ledger is cleared on compaction and on project activation, so an entry comes back. The S2 amendment of 2026-11-24 governs, but the decision text is the first thing a reader meets.

**Where it came from.** Final review of S2 (T2 minor). The block header says once per agent.

**What would close it.** When the ADR is ruled (after the 7-day measure), rewrite the decision paragraph to say once per agent ledger. Edit it through `codescout call doc` with a `body_edits` `edit`.

## Closed

ADR 2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a was superseded on 2026-12-21 by [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]] and [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]], whose text states per-agent ledger delivery.
