---
kind: entry
status: open
title: Runner eprintln! calls can panic on a hung-up terminal
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/cli/py/run.rs
status_since: 2026-11-18
---

**What is open:** `eprintln!` panics when stderr is a terminal that has gone away. Only the two lines printed after a run that a signal stopped go through `eprintln_or_lose`. Four other calls do not: `src/cli/py/run.rs:136` and `:151`, `src/cli/py/env.rs:785` and `:804` (lines at `c204a1f66`). Re-review 3 read this in the code; it was not reproduced. One way to hit it: SIGHUP ignored at start, then a `sync` that ends after the hangup. The run then exits 101, or aborts in a release build (`panic = abort`), although the stamp is already written.

**What would close it:** route those four lines through `eprintln_or_lose`, with a pty test that closes the master during a `sync`.
