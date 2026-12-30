---
kind: entry
status: done
title: detect_worktree_info does not resolve a relative gitdir of a git submodule from outside the member
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `box-measures-show-and-wave7-residuals` (`05c645cf2`): `codescout index --status -p <super>/member` resolves `superproj@member` when run from inside `member` and `unnamed@member` from elsewhere, because `detect_worktree_info` (`src/prompts/mod.rs`) does not join a relative `gitdir:` pointer with `root`.

**Next step:** Join a relative `gitdir:` path with `root` in `src/prompts/mod.rs` and add a unit test.

## Closed

Fixed in 6a97655f7 and bd21b262f (merged into experiments): detect_worktree_info resolves relative gitdir: pointers from the checkout root rather than process cwd, and names nested submodules by their path below modules/ encoded with %2F.
