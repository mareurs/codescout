---
kind: entry
status: fixed
title: The nested-worktree routing fix for entry update and readme get probably does not apply on Windows path spellings
closed: 2026-12-26
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-26 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-26
unverified: Windows behaviour not tested. The mismatch is read from std's path parsing by one reviewer; no run on Windows, no test.
---

## Summary

Lifecycle tools part 1 routes `doc(update)` on an entry, and `doc(get)` on a collection readme, by deriving a repo-relative path from a catalog row's `abs_path`. For a row inside a nested worktree (`<main>/.worktrees/x/docs/trackers/...`) the fix `5bfeeee11` narrows the root with `util::door_root`. On Windows the catalog stores `//?/C:/..` while a native root is `\\?\C:\..`; the final review of the fix wave read that `Path::strip_prefix` probably does not match them. If so, the narrowing never applies there and the nested-worktree entry silently takes the generic update path. Code is on `integration/identity-lifecycle-20261114` (`18e0ad3c2`), not yet on `experiments`.

## Symptom (Effect)

On Windows, a main-checkout session that updates an entry in a nested worktree writes an undeclared status with no `status_since` (generic path), and a readme get in that case returns prose with no table, with no message. No data loss. No worse than before the lifecycle tools branch.

## Reproduction

Unverified, not run, and not runnable on this Linux host. The reviewer read `mod.rs` lines 401-409 and `util.rs` `descends_without_link` against std's `parse_prefix`. No test covers the Windows spelling for this narrowing.

## Environment

Windows, catalog abs_path in the `//?/C:/..` spelling, root in the `\\?\C:\..` spelling. Branch `integration/identity-lifecycle-20261114` at `18e0ad3c2`.

## Root cause

Probable, unconfirmed: `Path::strip_prefix` on mixed verbatim spellings. The helper `windows_comparable` in `tools/mod.rs` exists for this and is used by `containing_root` and `rel_path_below`, but the narrowing step through `door_root` and `descends_without_link` is not shown to use it.

## Evidence

- Final-review re-review of the fix wave, Minor 3 (from reading std's `parse_prefix`; the reviewer could not check it on this host).
- The Task 9 review found the same class in `root_and_rel_path` (Important) and it was fixed with `windows_comparable`.

## Hypotheses tried

None run.

## Fix

Not started. Route the narrowing through `windows_comparable`, then add a unit test with both spellings (a pure string test needs no Windows host if the comparison is made on normalised strings).

## Tests added

N/A: no fix yet.

## Workarounds

On Windows, update an entry through a session whose root is the worktree itself.

## Resume

Open. Parked in the memory `tracker-lifecycle-parked-items` (§ Parked from tools part 1) and in session log entry F-5 (`tracker-organization-session-log`).

## References

- docs/trackers/tracker-organization-session-log.md (F-5)
- docs/superpowers/plans/2026-11-14-tracker-lifecycle-tools-part-1.md (Tasks 9 and 10)

## Now

Fixed in `5791e66e0` and `356b86892` (merged into `experiments` at `691e3e639`; passed full Linux gate `15,329/15,329` at `32b1d3af8`).

- Exposed `crate::librarian::tools::windows_comparable` as `pub(crate)` and updated `src/librarian/util.rs::descends_without_link` (`descends_without_link_with` / `windows_descent`) so Windows mixed verbatim spellings (`\\?\C:\...`, `//?/C:/...`, plain `C:\...`) normalize through the same rule as `containing_root` and `rel_path_below`, while keeping bare drives (`C:`) distinct from drive-rooted (`C:/...`), probing `candidate`'s own prefixes, and failing closed on `symlink_metadata` errors.
- Verified on Linux: `133/133` targeted tests (`librarian::util`, `containing_root_tests`, `link_dir_tests`, `read_door_tests`, `lifecycle_update_tests`, `get_table_tests`), `cargo clippy --lib --tests -- -D warnings`, `cargo clippy --lib --no-default-features -- -D warnings`, and full gate.
- Added `#[cfg(windows)] fn door_root_narrows_nested_worktree_across_windows_verbatim_spellings` to pin production `cfg!(windows)` wiring (not yet executed on a Windows host; awaits Windows CI).

## Fix provenance

- **SHA:** `5791e66e04a025c2bf0b6b45d8de21826778abc1` (`experiments`)
- **patch-id:** `9ac40058fa06fef4e6853b084483d36cc7e8d9ba`
- **SHA:** `356b868929256aaffafc65245d2ce6b8363616d4` (`experiments`)
- **patch-id:** `e4c3f5a23867f3f8d151ac7dcd71acdaf3bf04e8`
