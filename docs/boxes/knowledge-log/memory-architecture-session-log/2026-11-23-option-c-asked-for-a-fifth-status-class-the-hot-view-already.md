---
kind: entry
status: open
title: Option C asked for a fifth status class; the hot view already keeps a deferred entry out until its revisit_by is due
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-1 — Option C asked for a fifth status class; the hot view already keeps a deferred entry out until its revisit_by is due

**Valid:** dated 2026-11-23

**Observed:** The option C synthesis of this session said that reference knowledge in a box (research findings, the procedures of the `debug` box) needs a new status class that is neither hot nor terminal. The code already has one. `StatusClass` has exactly four classes (`src/librarian/lifecycle/schema.rs:17-22`). `hot_view` (`src/librarian/lifecycle/hot_view.rs:120-215`) lists a `Blocked` or `Deferred` entry only when its `revisit_by` is due or when it is a suspect decision. A deferred entry that is not due stays out of the hot view and is not terminal.

**Plan said:** add a status class `reference` to `StatusClass` and teach `hot_view` to skip it.

**Reality:** declare a status word of class `deferred` (for example `reference: deferred`) and give each entry a `revisit_by` date. The entry is not hot until that date, and on that date it comes back as revisit-due. So the review date is also the staleness review of the knowledge, with no new code.

**Evidence:** The `debug` box readme (`docs/boxes/knowledge/debug/readme.md`) declares `current: open`, `stale: open` and `stale_after: 60d`, so its reference recipes are hot by design (15 hot in the `codescout box` view of 2026-11-23).

**Cost avoided:** a fifth `StatusClass` variant touches every `match` on `StatusClass` and the schema parser. The deferred form needs only readme changes.

**Limit:** a `deferred` entry with no `revisit_by` counts as `unclassified` in `hot_view` (same function), so every reference entry must carry the date. `StatusClass::needs_revisit` already requires it for `Blocked` and `Deferred`.

**Index row:** | F-1 | 2026-11-23 | med | plan-drift | open | **Option C asked for a fifth status class; deferred + revisit_by already does it** |
