---
kind: entry
status: open
title: 'box-files: the derived index scan is a ninth listing'
created: 2026-11-24
entry_kind: friction
log:
- '2026-11-24 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-24
---

**What happened:** The plan listed seven `ls-files` sites for Task 1 and a grep added `key_gate.rs`. The Task 1 review found a ninth: `src/librarian/derived/scan.rs` `scanned()` walks git2 trees, not `ls-files`, so a grep for `"ls-files"` cannot find it. It keys every `.md` blob, and it feeds `KeyIndex::build` in `derived/build.rs`.

**What I did:** Sent a fix round to the Task 1 implementer to filter `scanned()` with `entry_files_of`.

**Worth keeping:** A "list every producer of paths" scout must grep for the git2 tree walk (`walk`, `TreeEntry`) as well as `ls-files`.
