---
id: d372d3a36336b251
kind: bug
status: fixed
title: worktree_main_root maps a submodule worktree to the superproject and a relative pointer to a relative path
owners:
- marius
tags:
- cluster/unclassified
- worktrees
closed: 2026-11-16
opened: 2026-11-13
severity: low
unverified: STANDING Whether a real session uses a submodule worktree or relative worktree paths was not established. `CurrentProject::resolve` on a submodule worktree was not tested directly; the helper it calls is.
---

# BUG: worktree_main_root maps a submodule worktree to the superproject and a relative pointer to a relative path

## Summary

`util::path_security::worktree_main_root` cuts a `gitdir:` pointer at the first `.git` component and returns that prefix. It has no `worktrees` check and does not resolve relative pointers. `CurrentProject::resolve` pairs it with `is_linked_worktree`, which only requires a `worktrees` component. Two layouts then give a wrong `main_root`.

## Class fit

cluster/unclassified: two helpers whose combined contract is narrower than either one's doc.

## Symptom (Effect)

- A linked worktree of a SUBMODULE has the pointer `gitdir: <super>/.git/modules/<sub>/worktrees/<name>`. `is_linked_worktree` is true; `worktree_main_root` returns `<super>`. `CurrentProject.main_root` then names the superproject, which also feeds umbrella lookup (`current_project.rs` ~44-46).
- A worktree created with `worktree.useRelativePaths` has a relative pointer. `worktree_main_root` returns a relative path such as `..` or `../..`, which is not a root.
- The helper's doc (`path_security.rs` ~1219-1225) says it answers only for linked worktrees, but it answers for any `gitdir:` pointer.

## Reproduction

Build a repository with a submodule and run `git worktree add` inside the submodule; or `git config worktree.useRelativePaths true` and add a worktree; then call `CurrentProject::resolve` on the worktree. Plan C1 tests (`cite_text.rs`) build the pointer files directly and show both mappings through `repository_root` before its own gate.

## Environment

Any layout with a submodule worktree or relative worktree paths. Rare.

## Root cause

`worktree_main_root` splits on the first `.git` component and never checks that the git dir sits directly in `<main>/.git/worktrees/`. Plan C1 Task 3 works around it inside `cite_text::repository_root` (parent equality, an absolute main root, a `.git` directory) and left the shared pair unchanged because `CurrentProject::resolve` uses it.

## Evidence

Task 3 fix rounds 2 and 3 of Plan C1 (commits 3555f6904 and c8d930394) and their re-reviews; the tests `a_worktree_of_a_submodule_is_not_the_superprojects_checkout` and the relative-pointer tests in `src/librarian/catalog/cite_text.rs`.

## Hypotheses tried

None.

## Fix

`worktree_main_root` (`src/util/path_security.rs`) now answers only for the exact shape `<main>/.git/worktrees/<name>`:

- It resolves a relative pointer against the worktree root (the directory of the `.git` file) and cleans `.` and `..` lexically, so the result is always an absolute path.
- It returns `None` for a submodule worktree (`<super>/.git/modules/<sub>/worktrees/<name>`), for a pointer with no `.git` and `worktrees` components in that order, and for a bare repository.
- Its doc comment now states this. The old doc said it answered only for linked worktrees, and it answered for any pointer.

Not done: the duplicate gate in `cite_text::repository_root` still stands. It is harmless, and removing it is a cleanup, not part of this bug.

## Fix provenance

- **SHA:** `b87e4fc0a` (`experiments`)
- **patch-id:** `69afa9b8958f08f464506e11ca48865b4374ee51`

## Tests added

In `src/util/path_security.rs` (module `git_pointer_read_tests`): `a_submodule_worktree_pointer_gives_no_main_root`, `a_relative_pointer_is_resolved_against_the_worktree_root` and `a_pointer_that_is_not_a_worktree_admin_dir_gives_no_main_root`. Measured 2026-11-16 before the fix: all three failed with the wrong answers of the bug (`/somewhere/super` and `../main`). After the fix they pass, and so do the 262 tests that match `git_pointer_read_tests`, `current_project` or `worktree`. A full `cargo nextest run --workspace --features local-embed` showed no test that depends on another pointer shape; its only failures were two tool-surface budget tests (fixed in the `cites` bug) and two `codescout-embed` tests that need `CODESCOUT_TEST_ONNX_DIR`. A test of `CurrentProject::resolve` itself on a submodule worktree was not written.

## Workarounds

None are needed after `b87e4fc0a`.

## Resume

Fixed by `b87e4fc0a`. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate.

## References

- docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md
