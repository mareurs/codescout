---
kind: entry
status: dropped
title: Harder-task benchmarks for code-intelligence tool evaluation (research 2026-11-04)
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `research/harder-task-benchmarks-20261104` on 2026-12-14.**

Question: which benchmarks are harder than SWE-bench-style single fixes, test whether navigation/search tools help coding agents, and could suit a Rust-heavy study. Method: 5 cheap haiku research workers (researcher MCP; 2 of 5 returned nothing: backend "No sources found" / empty summaries) plus the controller fetching primary pages with WebFetch (a small model summarises the page, so numbers are single-source; two pages were truncated). Nothing here was run or re-measured by us.

## Parts

- [[harder-task-benchmarks-for-primary-source-findings-fetched]] Harder-task benchmarks for: Primary-source findings (fetched 2026-11-04)
- [[harder-task-benchmarks-for-not-established]] Harder-task benchmarks for: Not established
- [[harder-task-benchmarks-for-fresh-rust-pool-feasibility-gh]] Harder-task benchmarks for: Fresh Rust pool feasibility (gh count, 2026-11-04, read-only, no spend)
- [[harder-task-benchmarks-for-validation-pass-over-the-six-best]] Harder-task benchmarks for: Validation pass over the six best repos (gh + git only, 2026-11-04; no build, no model)
- [[harder-task-benchmarks-for-implications-for-the-setup-ab]] Harder-task benchmarks for: Implications for the setup-ab study (my reading, not measured)

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
