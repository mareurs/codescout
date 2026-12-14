---
kind: entry
status: dropped
title: 'Tracker lifecycle: Decided (measured 2026-11-11 on docs/issues, entry W-3 in tracker-organization-session-log)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

- Default grace for `terminal_in_live_dir` is 30 days (69 findings at 14 days, 1 at 30).
- `terminal_in_live_dir` applies to ledgers only; a stream is archived whole.
- `cited_target_closed` covers every non-terminal entry (blocked and deferred included).
- Two readmes in one collection folder: the first in path order is the readme; every other one is `TreeProblem::DuplicateReadme(rel_path)`, reported as `collection_invalid` with problem `duplicate_readme`. A duplicate's frontmatter is parsed once, so its `closed:` still counts. Consequence (ruling R1, F-2 in the session log): a broken first readme now fails the collection even when a second readme is good.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
