---
kind: entry
status: live
title: How does the retrieval score change across CODESCOUT_BM25_BOOST values?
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
<!-- audit-doc-refs:ignore-refs `.worktrees/bench` — a directory name in a command, not a path of this repository -->

**Measures:** Score table across `CODESCOUT_BM25_BOOST` values; the `cr1200` variant sweeps the current best cell and indexes once

**Run:** `./scripts/sweep-bm25-boost.sh [binary]`. The script stays in `scripts/`: it is a shell script, and `src/retrieval/config.rs` points at it.

**Know before you run it:** **The expected-file lists are relative to the PINNED bench corpus** (`.worktrees/bench`, detached at `ede25e69`) — not to current HEAD. Several of those paths have since been deleted or merged on `experiments`, so checking them against HEAD tells you nothing
