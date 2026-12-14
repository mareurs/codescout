---
kind: entry
status: dropped
title: 'Tracker lifecycle: what is built, and what is parked (updated 2026-11-14, after tools part 1 landed on the integration branch)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Moved from the topic `tracker-lifecycle-parked-items` on 2026-12-14.**

Plans L-A (core), L-B (core completion), a follow-up (30-day grace, ledger-only `terminal_in_live_dir`) and the lifecycle cleanup plan (`docs/superpowers/plans/2026-11-12-tracker-lifecycle-cleanup.md`, spec `…/specs/2026-11-12-lifecycle-cleanup-design.md`) are on `experiments` (cleanup merged fast-forward, tip 3c7a2d3d9). Code: `src/librarian/lifecycle/` (layout, schema, entry, relations, naming, tree, checks, checks/tests, table, scan, testkit; since then also collection, write, address, anchor, anchored, box_folder, hot_view, listing, log, ranking, relayout, timeline). Spec: `docs/superpowers/specs/2026-11-11-tracker-lifecycle-design.md`. Plans: `docs/superpowers/plans/2026-11-11-tracker-lifecycle-plan-{a-core,b-core-completion}.md`.

## Parts

- [[tracker-lifecycle-pinned-contracts-do-not-change-without]] Tracker lifecycle: Pinned contracts (do not change without telling the identity session)
- [[tracker-lifecycle-decided-measured-2026-11-11-on-docs-issues]] Tracker lifecycle: Decided (measured 2026-11-11 on docs/issues, entry W-3 in tracker-organization-session-log)
- [[tracker-lifecycle-closed-by-the-cleanup-sha-patch-id-prefix]] Tracker lifecycle: Closed by the cleanup (SHA / patch-id prefix)
- [[tracker-lifecycle-built-the-write-core-merged-2026-11-14]] Tracker lifecycle: Built: the write core (merged 2026-11-14, fast-forward to 941a5ad19)
- [[tracker-lifecycle-built-lifecycle-tools-part-1-landed-2026]] Tracker lifecycle: Built: lifecycle tools, part 1 (landed 2026-11-14 as 18e0ad3c2; checked 2026-11-27: it is an ancestor of experiments, and the branch integration/identity-lifecycle-20261114 no longer exists)
- [[tracker-lifecycle-parked-from-tools-part-1-rulings-were-in]] Tracker lifecycle: Parked from tools part 1 (rulings were in the SDD ledger, which dies with its worktree; this is the copy)
- [[tracker-lifecycle-open-design-inputs-for-the-l-b2-plan-from]] Tracker lifecycle: Open design inputs for the L-B2 plan (from the write-core final review)
- [[tracker-lifecycle-parked-not-in-any-plan-yet]] Tracker lifecycle: Parked, not in any plan yet
- [[tracker-lifecycle-process-lessons]] Tracker lifecycle: Process lessons

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
