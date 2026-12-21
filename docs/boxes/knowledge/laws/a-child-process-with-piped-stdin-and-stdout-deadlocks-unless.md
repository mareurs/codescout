---
kind: entry
status: in-force
title: A child process with piped stdin and stdout deadlocks unless a thread feeds stdin
anchors:
- src/cli/boxes/files.rs sha256:b4cbddf58496984b065ad7463c12df7b1b15592f1f7b0325c671133d28b1f277
created: 2026-11-25
entry_kind: gotcha
log:
- '2026-11-25 new created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-26 new confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-21
---

## What surprises
`git check-ignore --stdin` writes its answer while it still reads paths. A caller that writes all paths first and then reads fills the stdout pipe, git blocks, and the write blocks. 20,000 paths of 70 bytes timed out at 60 s.

## Way round
Move stdin to a scoped thread and read with `wait_with_output` on the caller's thread, then join the writer (`refuse_ignored`, `src/cli/boxes/files.rs`). The test in that file sends 20,000 paths behind a timeout.

## Reaffirmed

2026-12-21: Checked src/cli/boxes/files.rs: refuse_ignored still feeds stdin on a std::thread::scope thread while wait_with_output drains stdout; the 20,000-path timeout test is still present.
