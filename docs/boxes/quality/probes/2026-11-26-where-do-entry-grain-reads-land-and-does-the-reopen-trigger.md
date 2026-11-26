---
kind: entry
status: live
title: Where do entry-grain reads land, and does the reopen trigger of Layer 5a fire?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- librarian
---

**Measures:** Where entry-grain reads land: the two exactly-attributed paths (`doc(get, heading=…)`, `librarian(context, anchor_id=<slug>:<local>)`), the two-hop buffer **leak** Layer 5a was scheduled to close, and the artifact-grain population beside it — all bucketed into three eras. Holds the trigger that would reopen 5a

**Run:** `codescout py <attached script> [--window-hours 30] [--trigger] [--collisions] [--integrity] [--json]`; `--trigger` exits **1** when the reopen condition fires

**Know before you run it:** The leak count is a **floor**: only two-hop chains are followed, and usage.db is retention-swept. Every join is scoped to `session_id` (not `cc_session_id`, wrong on ~31% of rows) because `store_tool` mints handles from a truncated 32-bit timestamp *and* dedups by content hash — run `--collisions` rather than trusting that; baseline 2 of 253. `names_entry_token` matches the token word-shape, so a heading merely *mentioning* `R-91` counts as an entry read — it over-counts, never under. Buckets are wall-clock, not workload: read the ratio against `artifact_calls`, never the raw count. Baseline 2026-08-21 (recent 30h / prior 30h / older ≈16d): leaked entry-grain **4 / 4 / 30**, anchored entry-context **4 / 0 / 0** — and all four are one anchor from Layer 4's own smoke tests, so the trigger reads `holds`. Calibrated against hand-written SQL on the same window: exact on every era-invariant metric
