---
kind: entry
status: open
title: 'size: run_command loses the output when a middle filter has a prefix that a replay may not run and the producer is slow'
created: 2026-12-31
entry_kind: bug
log:
- '2026-12-31 open created codescout:442f0c8f-de63-46dc-98b6-4c274c76b45c'
severity: low
status_since: 2026-12-31
---

**Summary:** `slow | TZ=UTC grep x | head -5` runs to `timeout_secs` and gives no filter output; the plain shell ends early and prints five lines. The same with `command` or `sudo` before a filter that is not the last one.

**Root cause:** the last filter is bare, so the capture drains the producer to the timeout. Then the replay is refused, because `prefix_is_replayable` (`src/tools/command_summary.rs`) does not accept the prefix of the middle filter. `filter_ends_its_producer` looks for a prefix on the last stage only, so that `cargo test | LC_ALL=C grep x | head -5` keeps the whole capture.

**Evidence:** found by reading in a review on 2026-12-31, not run. Older than the repairs of that day.

**Fix:** None yet. End the producer early also when a stage has a prefix that cannot be replayed: there the drain can only lose the output.
