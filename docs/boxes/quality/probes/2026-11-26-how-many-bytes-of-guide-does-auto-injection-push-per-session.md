---
kind: entry
status: live
title: How many bytes of guide does auto-injection push per session, and which topics and tools cause it?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- guides
---

**Measures:** Guide **auto-injection delivery** across Claude Code transcripts: bytes pushed per session, per-topic share, duplicate share, which tool triggered each topic, and the dev/normal and pre/post-fix slices

**Run:** `codescout py <attached script> [--main-only] [--fix-date YYYY-MM-DD] [--json]`

**Know before you run it:** **Delivery, never use** — the use half is not scriptable (see [`docs/evals/2026-08-27-guide-injection-use.md`](../../../evals/2026-08-27-guide-injection-use.md), n=81 injections, 66.7% unused). Counts **auto-injections only**, not explicit `get_guide()` fetches — so a topic reading 0 here may still be fetched. Two traps already burned: every injection carries **two** markers (opening + closing) so naive counting doubles, and guide files **grow** (`tracker-conventions` 10,377 → 34,333 B in ten days), so applying today's file size to a historical injection overstated the corpus **1.17×** — this measures the bytes actually between the markers. Guard rejects marker-bearing `tool_result`s whose trigger is not `mcp__codescout__*` or which carry >2 markers (a transcript being *read*, not an injection); 3 of ~4,200 at baseline. Dedupes session-ids present under two profiles (49 of 1,705). Subagent transcripts **share the parent's ledger**, so `--main-only` is the session-level view. Baseline 2026-08-27: 1,705 unique sessions, post-fix clean slice **31,899 B/session, median 3 injections, 8% duplicate**; `librarian`+`tracker-conventions` = **72%** of bytes; **4 topics never auto-injected** (28,186 B, 27% of the corpus)
