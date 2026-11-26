---
kind: entry
status: live
title: What is the retrieval quality of the TC suite on the Qdrant stack?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- retrieval
---

**Measures:** Retrieval quality — the TC suite, Qdrant stack only since Phase 7

**Run:** `./scripts/run-tc-benchmark.sh > /tmp/stack.json`, or the `.py` with `--binary` / `--project-path`. The script stays in `scripts/`: `scripts/run-tc-benchmark.sh` runs it by path and `scripts/sweep-bm25-boost.sh` calls it.

**Know before you run it:** Scores against expected-file lists naming **codescout's own tree**, so any other corpus yields meaningless numbers. Results log: [`trackers/retrieval-benchmark.md`](../../../trackers/archive/retrieval-benchmark.md)
