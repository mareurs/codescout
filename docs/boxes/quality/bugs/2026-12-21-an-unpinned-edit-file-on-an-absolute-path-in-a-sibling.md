---
kind: entry
status: fixed
title: An unpinned edit_file on an absolute path in a sibling linked worktree answers wrote_to with the main checkout root
tags:
- edit-tools
anchors:
- src/tools/core/types.rs#annotate_write_root sha256:2633cb57210783a4f196d96af3e84f05d47edf2d19740fc06021880d80d9ba4a
closed: 2026-12-21
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4'
- '2026-12-21 open -> landed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: low
status_since: 2026-12-21
---

## Summary

An unpinned `edit_file` whose `path` is an absolute path inside a linked worktree that lies outside the active project's root (a sibling directory such as `<repo>-feature/`) answers `"wrote_to": "<main checkout root>"` beside `"abs_path": "<worktree>/<file>"`. The write lands in the worktree file, which is right; `wrote_to` names the main checkout, which is wrong, and on a checkout that other sessions share it costs a `git status` in both trees each time to prove nothing touched the main one. Seen four times on 2026-12-15 and 2026-12-16 in a consumer repository, codescout 0.15.0.

## Reproduction and cause

Reproduction (not run here; from the four observed calls): a repository with a linked worktree at a sibling path, the main checkout active, `edit_file(path="<sibling-worktree>/docs/x.md", ...)` with no `workspace`. The answer carries `wrote_to` = main root and `abs_path` = the worktree file; `git status` shows the change in the worktree only.

Cause (read on `experiments`, 2026-12-21): in `src/tools/core/types.rs` the call site (~L1913-1925) runs `annotate_write_root` before `annotate_write_path`. `annotate_write_root` skips `wrote_to` only when the response *already* carries an absolute `abs_path` outside the root (the guard added by `5d67efd21` for [[2026-12-15-an-approved-create-file-replay-names-the-handle-and-active]]). `edit_file` answers a bare `"ok"`, so at that point there is no `abs_path`; `wrote_to` = root is inserted, and only then `annotate_write_path` adds the worktree `abs_path`. The guard is order-dependent and misses every tool whose own answer has no `abs_path`.

## Fix idea

Compute the write target before `annotate_write_root` (or run `annotate_write_path` first) and skip, or set `wrote_to` to the containing checkout, when the target is outside `root`. Regression case: an unpinned `edit_file` on an absolute path in a sibling worktree must not answer `wrote_to` = main root.

Promoted from a consumer repository's frictions box (filed there 2026-12-16).

## Now

Fixed in `ff6d7e240` (`patch-id` `08880771b5ed197962ad15aa5d44eb1175a0628f`) on `fix/wave-e`: `annotate_write_path` now runs before `annotate_write_root` (both after `strip_paths_in_value`) in `src/tools/core/types.rs`, and `path_is_under_root` normalizes paths canonically/lexically so `..` traversal into a sibling worktree is also treated as external. Verified by targeted unit tests (623/623 passed, including new `an_unpinned_edit_file_on_an_absolute_path_in_a_sibling_worktree_omits_wrote_to` with direct, `..` traversal, and inside-root positive control) and `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Awaiting `./scripts/rb.sh` rebuild and live replay.

## Closed

Fixed in `1f18709ee` (`patch-id` `08880771b5ed197962ad15aa5d44eb1175a0628f`) and live-verified on rebuilt `target/release/codescout` (`2026-12-21 22:51:08`) via MCP stdio (`codescout start`) in a scratch repo with a real sibling linked worktree (`main` + `feat`): (1) `edit_file` on direct sibling path `<feat>/docs/x.md` (approved `@ack_*` replay) wrote `"after\n"`, returned `abs_path` and omitted `wrote_to`; (2) `edit_file` on traversal path `<main>/../feat/docs/x.md` (approved `@ack_*` replay) wrote `"again\n"` and omitted `wrote_to`; (3) positive control `edit_file` on `<main>/inside.txt` wrote `"two\n"` and kept `wrote_to = <main>`.
