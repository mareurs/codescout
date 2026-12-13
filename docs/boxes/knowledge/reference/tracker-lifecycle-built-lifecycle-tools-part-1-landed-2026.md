---
kind: entry
status: dropped
title: 'Tracker lifecycle: Built: lifecycle tools, part 1 (landed 2026-11-14 as 18e0ad3c2; checked 2026-11-27: it is an ancestor of experiments, and the branch integration/identity-lifecycle-20261114 no longer exists)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

Plan `docs/superpowers/plans/2026-11-14-tracker-lifecycle-tools-part-1.md`, subagent-driven, 11 tasks plus one fix wave; gate green on the merged tree (lean 10277, default 10372, python 1836). Commits carry `Session-Id: 31731474-…` (the lifecycle session). What it adds: the combined `update_entry` and the revisit rule, the reserved-field-name rule, `load_collection`/`load_collection_dir`, `collection_readme`, an exclusive write helper (named `insert_and_create_exclusive_with` then; no fn of that name is in the tree now), `doc(create)` entry mode and collection mode, `doc(update)` on an entry (routes by `layout::place` giving `Role::Entry`), `doc(get)` on a collection readme (entry table; a body selector `full`/`heading`/`headings`/`start_line`/`end_line` returns prose plus entries and no table). Path helpers `root_and_rel_path`, `rel_path_below`, `unrooted_placement`, `containing_root`, `windows_comparable` live in `tools/mod.rs`; never use `Path::strip_prefix` on a catalog abs_path (Windows `//?/C:/..` spelling). The read-door gate flags any `OpenOptions::new()` in production code: a write-only use needs an `ALLOWED` entry in `read_door.rs` (create.rs has one). Tool surface then: 57599 of `TOOL_SURFACE_CHAR_BUDGET` 57664 (65 left); the test constant in `src/server.rs` is 57_574 on 2026-11-27. Collections cannot be tagged at create (refused); `doc(update)` sets tags afterwards. Per-task reviews run no suite: a green per-task review proves nothing about the gate-only tests (read_door was red until the gate ran).
Landing rule of 2026-11-14, kept as history (its branch is gone; a later `integration/identity-e4-e8-20261117` exists): Plan D and these tools land on the shared integration branch; `experiments` gets ONE merge from it when the operator says all work is done. Each line: merge integration into its branch, gate that tree, announce by message, `git merge --ff-only` from `.worktrees/integration-identity-lifecycle`, announce again. Docs-only commits (plans, memories, bug files) still go on `experiments` and flow into integration by merging `experiments` into it.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
