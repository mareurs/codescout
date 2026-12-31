---
kind: entry
status: done
title: 'held: promote''s miss names no other collection (promote.rs is held by promote-anchor-forwarding)'
closed: 2026-12-31
created: 2026-12-31
entry_kind: residual
log:
- '2026-12-31 open created codescout:c7463d70-8a9f-42db-9841-ac14e941d81d'
- '2026-12-31 open -> done codescout:f3937d7f-09f6-4533-9e67-dbfd510252e2'
status_since: 2026-12-31
---

`found_elsewhere` (src/cli/boxes/read.rs) is not called at src/cli/boxes/promote.rs `resolve(&all, entry, key).map_err(Refusal::new)`.
Next: after promote-anchor-forwarding merges, wrap that error in `found_elsewhere(root, key, entry, why)`.

**Promoted from:** scratch box of session c7463d70-8a9f-42db-9841-ac14e941d81d, entry 2026-12-31-held-promote-s-miss-names-no-other-collection-promote-rs-is

## Closed

Done in bfff289bc: `source_of` in src/cli/boxes/promote.rs wraps the miss in `found_elsewhere`. Test: `promote_of_an_entry_of_another_box_names_the_box_that_holds_it`.
