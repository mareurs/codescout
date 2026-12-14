---
kind: entry
status: dropped
title: 'Box core part 1: Bugs filed (docs/issues/, commit ce940e2bf)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- `show` can take the wrong section as Now for a differently spelled Now heading. Fixed in `725cc06a0` (patch-id `905627db92888e4f211b2a57d3f9465a0dc17529`); the bug file is closed.
- One non-UTF-8 entry file made `list`, `show`, `find` and `check` refuse the whole box. Fixed (option B, the operator's choice) in six commits from `0a1016e49` to `1b4c173f7`, plan `docs/superpowers/plans/2026-11-21-box-unreadable-entry-file.md`, bug file closed with the SHA and patch-id of each. `load_collection_lenient` serves the read verbs, `check`, the open view, the root view and the hot view; writers keep the strict `load_collection`. Decided: `doc(action="get")` of a collection readme (`src/librarian/tools/get_table.rs`) keeps loading strictly, because the `doc` door returns data to programs; its refusal now names `codescout box <key> list` when that is true (commit `246daf3d2`, bug file closed as `wontfix`). Reopen only if a program-facing consumer needs the table of a damaged collection. Known limit of that remedy: a collection loaded from a legacy workspace root is not the one `codescout box` reads from the shell's directory; the test of the archived case does not prove the `!archived` half of the guard (no live folder of the same key).

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]

## Closed

Archived 2026-12-14 at the operator's word. Both bugs are fixed (725cc06a0; six commits 0a1016e49 to 1b4c173f7) and their bug files are closed.
