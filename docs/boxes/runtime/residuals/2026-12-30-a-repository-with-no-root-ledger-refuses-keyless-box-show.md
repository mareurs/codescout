---
kind: entry
status: done
title: A repository with no root ledger refuses keyless box show even when another collection holds the entry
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

Identified during `box-show-addresses-and-submodule-gitdir` (`bd21b262f`): `codescout box show beta` demands a `runtime/runtime` root ledger even when another collection (e.g. `q/two`) holds `beta`.

**Next step:** Let `show_keyless` (`src/cli/boxes/read.rs`) search other collections when `runtime/runtime` is absent.

## Closed

Fixed in 4a2c3c232, 2440e190e, and 5c4c9d069 (merged into experiments at 7be4bb3a0). root::refusal lets keyless box show pass in all spellings, and show_keyless searches the live collections when runtime/runtime is absent (answering with understood: <address> for one match, naming candidates on ties, and reporting unread/dangling-symlink files via LoadedCollection::not_read).
