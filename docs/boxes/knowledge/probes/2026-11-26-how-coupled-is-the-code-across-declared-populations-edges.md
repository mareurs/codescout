---
kind: entry
status: live
title: How coupled is the code across declared populations? Edges, cycles, reach-through and co-change
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- architecture
---

**Measures:** Coupling across **declared** source populations: static `(file → module)` lexical edges with the recountable raw list, population cycles, `ToolContext`/Agent reach-through per registered tool and per advertised action, historical co-change (Jaccard plus both conditionals), and cargo-tree package-line counts per feature lane

**Run:** `codescout py <attached script> all --repo <root> --history-limit 500 --output <file>`; `self-test` runs the inline fixtures, `python3 tests/test_architecture_boundary_probe.py` the 14 regressions

**Know before you run it:** **Every total is scoped to the five hand-drawn populations declared in [`research/2026-09-13-architecture-boundary-measurement.md`](../../../research/2026-09-13-architecture-boundary-measurement.md), never to the project** — the 2026-09-13 baseline classified 202 files and left **110** non-test Rust paths unclassified, so an edge count is a statement about those populations and nothing wider. Change the populations and the denominator moves with them; never compare totals across two definitions. Lexical, **not** compiler resolution: macros, re-exports, unqualified references and `cfg` blocks need explicit bounds, and a qualified concrete reference is not proof of bypassing a trait. **Exits 2 when shared HEAD moves mid-run, and both real runs did** — static/context source and Cargo metadata are materialized by `git archive` at the starting HEAD, but the live tool registry comes from the installed binary, which is not a verified build of that HEAD; the two identities must not be merged. Helper-expanded context footprints are heuristic, not call graphs: an unresolved route is reported as unknown and must never be read as zero. Six defects are filed against it, and two — both `cluster/addressing-without-an-escape-hatch` — invalidated the first run's totals by fabricating internal paths for external roots and truncating identifiers containing `as`; **the resulting 379 → 315 edge change was an instrument correction, never an architectural improvement.** Dependency weight counts unique printed package lines, not distinct crates, compile time or binary bytes. Baseline, bounds and verdict: [`research/2026-09-13-architecture-boundary-measurement.md`](../../../research/2026-09-13-architecture-boundary-measurement.md)
