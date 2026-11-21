---
kind: entry
status: open
title: 'Three structure debts left by box templates: an import cycle, two meanings of template, one change-detector test'
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: src/cli/boxes/core.rs
status_since: 2026-11-21
---

**Open.** Three debts the final review of box templates named and the controller parked (Opus, findings 6, 8 and 9).

1. `core.rs` imports `new::NEW_USAGE` while `new.rs` imports `core::RESERVED_KEYS`: a small cycle between two modules of `src/cli/boxes/`. Moving `RESERVED_KEYS` into `new.rs`, or both constants into `names.rs`, removes it.
2. `template` has two meanings. `CollectionSchema.template` (`src/librarian/lifecycle/schema.rs`) is the name of the template a box was made from. `LoadedCollection.template` (read at `create_lifecycle.rs`) is the text of the entry template. A name such as `made_from` or `template_name` for the first one removes the confusion.
3. The test `the_reserved_keys_name_the_binarys_own_commands` in `core.rs` compares a constant with its own literal. It is a change detector and cannot fail for a reason of behaviour.

**What would close it.** One refactor commit with no behaviour change; the gate is the check.
