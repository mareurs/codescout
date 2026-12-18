---
kind: entry
status: open
title: 'BL-80: measure where trackers apply spends its fixed 38 s'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-12-01-a-migration-costs-minutes-of-wall-time-trackers-apply-takes]]

**Next:** Add per-phase timing to `trackers apply --json`, then locate the fixed cost of about 38 s.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: `apply_run` src/cli/trackers.rs:764 has no phase timing; the per-source `blame_dates` at src/cli/trackers.rs:1089 is a suspect, not measured.
