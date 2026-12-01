---
kind: entry
status: fixed
title: tree answers "(empty directory)" for a missing path, a file, max_depth=0 and limit=0
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: high
status_since: 2026-11-17
surface: tree
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-005, reported 2026-11-17. Severity is high because a wrong answer has the same shape as a right one.

**Did:** Four calls in the codescout repository, home project active, nothing else running:

1. `tree(path="src/this/does/not/exist")`
2. `tree(path="src/main.rs")` (a file)
3. `tree(path="src", max_depth=0)`
4. `tree(path="src", limit=0)`

Control in the same state: `tree(path="src", depth=1)` lists 38 entries.

**Expected:** For a missing path, an error that names the nearest existing directory, as `symbols` and `read_file` do. For a file, the file's own line or an error that says it is a file. For `max_depth=0` and `limit=0`, a refusal or an explicit statement of what was returned and why.

**Got:** The same single line for all four: `(empty directory)`.

**Repro:** 4/4 on build `afac1bb72`, clean tree, no setup.

**Re-checked on the current build (2026-11-17, this session):** `tree(path="src/this/does/not/exist")` still answers `(empty directory)`. Cases 2 to 4 were not re-run. The renderer in `src/tools/tree.rs` returns that string for any empty or non-array `entries` list, so the three other cases are likely to share the cause (read, not run).

**Re-check 2026-11-17 (server build `325a43f86`, 8 commits behind HEAD):** reproduces in all four cases (missing path, a file, `max_depth=0`, `limit=0`: each `(empty directory)`). Filed as `docs/issues/archive/2026-11-17-tree-answers-empty-directory-for-a-missing-path-a-file-and-zero-limits.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`). `tree` refuses a missing path (naming the nearest directory), a file, `max_depth=0` and `limit=0`. Issue: `docs/issues/archive/2026-11-17-tree-answers-empty-directory-for-a-missing-path-a-file-and-zero-limits.md`. Unit-tested; not repeated through a rebuilt server.

**Verified live:** 2026-11-17 on server build `60382d8d6` (contains `7eab3a15d`): all four calls refuse, superseding the "not repeated through a rebuilt server" note above.

**Cost:** An agent that mistypes a directory name, or passes a file path, concludes the directory is empty and carries on with a false premise.

**Known?** No. Albert searched `docs/issues/` (including `archive/`) and `docs/trackers/frictions/` for "empty directory"; the hits are unrelated. Related friction: `docs/trackers/frictions/path-not-found-errors-name-no-existing-neighbour.md`.

**Idea:** Missing path: `RecoverableError` with the nearest existing directory. File path: say so. Zero `max_depth` or `limit`: refuse like other tools do, or print `0 entries shown of N`.
