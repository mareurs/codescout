---
kind: entry
status: done
title: TwoNames::note is partly false for a git submodule
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-30 open created codescout:6b089b00-5784-4142-aee1-238608e510bd'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: two-names-hints
status_since: 2026-12-30
---

codescout index stores a submodule under a worktree-style key, and the member's own search finds it (run by the review of the branch two-names-hints). The note of TwoNames (src/workspace.rs) still says that each side misses the code index of the other; only the memory part applies. index --verify and migrate-memories gave it before; codescout index gives it since that branch. Closes when: the note for a submodule names the memory points only.

## Closed

Fixed in 3961f2f4f and 05c645cf2 (merged in b6eb48ca7): for a git submodule TwoNames::note names memory points only and omits codescout index.
