---
kind: entry
status: open
title: A repository with no root ledger refuses keyless box show even when another collection holds the entry
claimed_by: 9bb52739
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `box-show-addresses-and-submodule-gitdir` (`bd21b262f`): `codescout box show beta` demands a `runtime/runtime` root ledger even when another collection (e.g. `q/two`) holds `beta`.

**Next step:** Let `show_keyless` (`src/cli/boxes/read.rs`) search other collections when `runtime/runtime` is absent.
