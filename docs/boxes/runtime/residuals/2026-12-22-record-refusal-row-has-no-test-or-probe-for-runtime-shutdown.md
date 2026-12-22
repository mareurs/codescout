---
kind: entry
status: open
title: record_refusal_row has no test or probe for runtime shutdown while its private-runtime job is in flight (043bd240d)
created: 2026-12-22
direction: box
entry_kind: residual
log:
- '2026-12-22 open created codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
- '2026-12-22 edited:source codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
source: bug sweep run 4, B1 baseline
status_since: 2026-12-22
---

Open: `CodeScoutServer::record_refusal_row` (`src/server.rs`) writes the refusal row on `spawn_blocking` with a private `current_thread` runtime and `shutdown_background()` (043bd240d). The test that commit added, `a_timed_out_search_does_not_panic_when_the_outer_runtime_shuts_down`, covers only `concept_search::attach::run_with_timeout`. Tests that go through `refuse_pin` read the row but do not shut the outer runtime down with the job in flight. The 81-stop probe did not discriminate old from new, see [[2026-12-20-codescout-writes-a-panic-to-codescout-crash-log-at-process]]. Also: `let Ok(runtime) = ... else { return; }` in the same closure drops the row without a trace.

First noted in [[2026-12-20-codescout-aborts-sigabrt-core-dump-when-a-thread-that]] (gap 2); filed here so it outlives that bug.

Would close it: a test that holds the job past `REFUSAL_RECORD_BUDGET` (a locked usage.db), shuts the outer runtime down, and is red without the private runtime.
