---
kind: entry
status: open
title: symbols has two more synchronous walks running on async tokio workers (library search and directory walk)
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: grep-missing-path-and-symbols-timeout
status_since: 2026-12-30
---

Identified during `d7e3c0f64` (`grep-missing-path-and-symbols-timeout`), read and not measured yet: two other synchronous walks in `src/tools/symbol/symbols.rs` (library search and directory walk) still run directly on async tokio worker threads.

**Next step:** Measure their latency and worker-stall duration on a large repository/library set, then wrap them with `run_blocking_until_dropped` if they exceed a few milliseconds.
