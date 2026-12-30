---
kind: entry
status: open
title: Stuck-chain hand-commit line in batch.rs omits git -C <root> when run from a subdirectory
claimed_by: 9bb52739
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: box-add-template-note-and-commit-subdir
status_since: 2026-12-30
---

Identified during `box-add-template-note-and-commit-subdir` (`ab56590c7`): while `uncommitted_readme_refusal` (`commit.rs`, `flush.rs`) and `say_not_recorded` (`record.rs`) now emit `git -C <root>` away from the root, `commit_by_hand` / `read_then_commit` in `src/cli/boxes/batch.rs` still emit root-relative `git diff` / `git commit` commands without `git -C <root>` when `box` or `box flush` runs from a subdirectory.

**Next step:** Pass `root` into `commit_by_hand` / `read_then_commit` in `src/cli/boxes/batch.rs` so they include `git -C <root>` when `cwd != root`.
