---
kind: entry
status: new
title: A child process with piped stdin and stdout deadlocks unless a thread feeds stdin
anchors:
- src/cli/boxes/files.rs sha256:fb43910cb84f3b9cdf5261d898b9192a6aee2fed8cf931b6ca56dda5c7e33582
created: 2026-11-25
entry_kind: gotcha
log:
- '2026-11-25 new created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## What surprises
`git check-ignore --stdin` writes its answer while it still reads paths. A caller that writes all paths first and then reads fills the stdout pipe, git blocks, and the write blocks. 20,000 paths of 70 bytes timed out at 60 s.

## Way round
Move stdin to a scoped thread and read with `wait_with_output` on the caller's thread, then join the writer (`refuse_ignored`, `src/cli/boxes/files.rs`). The test in that file sends 20,000 paths behind a timeout.
