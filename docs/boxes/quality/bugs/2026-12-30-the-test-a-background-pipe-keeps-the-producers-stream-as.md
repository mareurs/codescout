---
kind: entry
status: open
title: The test a_background_pipe_keeps_the_producers_stream_as_unfiltered_output can read 50001 lines where the producer wrote 50000
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:e6292c59-ac37-453e-a513-740893e6257f'
severity: low
status_since: 2026-12-30
---

**Seen:** 2026-12-30, once, in a full `cargo nextest run --workspace` in a linked worktree on a busy machine. The assertion `entry.stdout.lines().count() == 50000` (`src/tools/run_command/tests.rs`, `a_background_pipe_keeps_the_producers_stream_as_unfiltered_output`) read 50001.

**Not reproduced:** the test passed 6 times in a row alone, and in 3 later full runs of the same day. The change under test then (first box write, lock files) does not touch `run_command`.

**Not known:** which line is the extra one. The next failure needs it: make the assertion print the first line that is not the expected number of `seq 1 50000`. Two readings to test, neither verified: a line of another writer in the captured stream, or a line split at a chunk border.

**Close when** the extra line is named and its cause is removed, or the assertion names it and 100 runs under load show none.
