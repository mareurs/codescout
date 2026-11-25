---
kind: entry
status: open
title: Measure the Qdrant vector path against sqlite-vec and decide whether to drop Qdrant
created: 2026-11-22
entry_kind: experiment
log:
- '2026-11-22 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
source: 'conversation 2026-11-22, session 71d13fb6 (operator: measure first, later, maybe give up Qdrant to simplify)'
status_since: 2026-11-22
when: later
---

**Rests on:** [[2026-11-22-artifact-identity-e5-e8-rescout]]

## Question

Is Qdrant worth its cost as the vector backend of the derived index, or can codescout keep only a vector table in each checkout's `derived.db` (sqlite-vec) and remove the Qdrant path?

## Why it is open

On 2026-11-22 the operator chose option B for Plan E5a: a sqlite-vec user gets a vector table in `derived.db`; a Qdrant user gets a Qdrant collection keyed by derived chunk id. Two implementations behind one interface. The operator wants to measure the Qdrant path later and maybe give it up to simplify.

## What was measured already (2026-11-22)

sqlite-vec 0.1.9, 53,105 random 768-dim vectors (the chunk count of this checkout), file DB, WAL, Threadripper PRO 3975WX under load 6 to 26: k=200 p50 79.5 ms, p95 82.3 ms; k=1000 p50 165.4 ms; k=4096 p50 169.7 ms; at 106,210 vectors k=200 p50 149 ms (linear). numpy over plain BLOBs: k=200 p50 187 ms. File 173 MB. `semantic_find` starts at k=200 and doubles k on each widening. Script and results: the session scratchpad `vecbench/` (not committed; this entry holds the numbers).

## The experiment

- Instrument: the same queries through the real Qdrant collection and the real `derived.db` table once E5a has landed, on the real corpus, with real query vectors from `doc(find, semantic)` calls (not random vectors), p50/p95 per k, including filtered queries that widen.
- Also measure: what Qdrant costs to run (daemon, disk per collection, collections left by removed worktrees), and whether recall differs (Qdrant HNSW is approximate; vec0 is exact).
- What the instrument cannot see: latency under the load of 20 sessions at once, unless run then.

## What would decide it

- If the `derived.db` path stays under about 100 ms p50 for real filtered queries, or a smaller candidate count is enough, drop Qdrant: one store, no daemon, worktrees self-contained.
- If not, keep both.
