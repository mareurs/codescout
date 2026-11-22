---
kind: entry
status: done
title: 'Three structure debts left by box templates: an import cycle, two meanings of template, one change-detector test'
closed: 2026-11-22
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 done confirmed codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: src/cli/boxes/core.rs
status_since: 2026-11-22
---

**Done** in `1e35fbe76` on `experiments` (patch-id `65842e065f745bb19da2a0e0792858af0c390dc3`; local, not pushed; gate green: FMT, CLIPPY, LEAN and DEFAULT exit 0, Python 2282 passed). `RESERVED_KEYS` now lives in `new.rs` (`core.rs` imports `new::NEW_USAGE` only, no cycle; it was not moved to `names.rs` because `names.rs` imports `core`, which would keep a cycle). `CollectionSchema.template` is `template_name`; the readme key stays `template`. The change-detector test is removed; the loop over `new`, `help` and `scratch` in `new.rs` pins the behaviour. Session 913e8652 was told (notice 115): its Task 9 imports `super::new::RESERVED_KEYS`. Three debts the final review of box templates named and the controller parked (Opus, findings 6, 8 and 9).

1. `core.rs` imports `new::NEW_USAGE` while `new.rs` imports `core::RESERVED_KEYS`: a small cycle between two modules of `src/cli/boxes/`. Moving `RESERVED_KEYS` into `new.rs`, or both constants into `names.rs`, removes it.
2. `template` has two meanings. `CollectionSchema.template` (`src/librarian/lifecycle/schema.rs`) is the name of the template a box was made from. `LoadedCollection.template` (read at `create_lifecycle.rs`) is the text of the entry template. A name such as `made_from` or `template_name` for the first one removes the confusion.
3. The test `the_reserved_keys_name_the_binarys_own_commands` in `core.rs` compares a constant with its own literal. It is a change detector and cannot fail for a reason of behaviour.

**What would close it.** One refactor commit with no behaviour change; the gate is the check.
