---
kind: entry
status: open
title: 'held: promote''s miss names no other collection (promote.rs is held by promote-anchor-forwarding)'
created: 2026-12-31
entry_kind: residual
log:
- '2026-12-31 open created codescout:c7463d70-8a9f-42db-9841-ac14e941d81d'
status_since: 2026-12-31
---

`found_elsewhere` (src/cli/boxes/read.rs) is not called at src/cli/boxes/promote.rs `resolve(&all, entry, key).map_err(Refusal::new)`.
Next: after promote-anchor-forwarding merges, wrap that error in `found_elsewhere(root, key, entry, why)`.

**Promoted from:** scratch box of session c7463d70-8a9f-42db-9841-ac14e941d81d, entry 2026-12-31-held-promote-s-miss-names-no-other-collection-promote-rs-is
