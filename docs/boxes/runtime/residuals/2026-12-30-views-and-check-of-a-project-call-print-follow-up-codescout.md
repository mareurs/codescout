---
kind: entry
status: done
title: Views and check of a --project call print follow-up codescout box commands without --project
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

Identified during `box-cli-subdir-project-and-garden-gpg` (`7ee39f1af`): while all write verbs now carry `--project <dir>` in their printed follow-up notes and refusals, read views and `check` (`evaluate_run` in `src/cli/boxes/mod.rs`, `pending.rs`, `open.rs`, `read.rs`, including the pointer `commands in codescout box --json`) still print bare `codescout box ...` commands without `--project <dir>`.

**Next step:** Decide whether `evaluate_run` (`src/cli/boxes/mod.rs`) should thread `--project <dir>` through view/check command pointers in `pending.rs`, `open.rs`, and `read.rs`.

## Closed

Fixed in cff2d7f95 and 05c645cf2 (merged in b6eb48ca7): views, check, check --garden, and refusals carry --project <dir> when the call passed --project.
