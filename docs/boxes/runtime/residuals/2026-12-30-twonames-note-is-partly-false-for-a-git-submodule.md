---
kind: entry
status: open
title: TwoNames::note is partly false for a git submodule
created: 2026-12-30
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-30 open created codescout:6b089b00-5784-4142-aee1-238608e510bd'
source: two-names-hints
status_since: 2026-12-30
---

codescout index stores a submodule under a worktree-style key, and the member's own search finds it (run by the review of the branch two-names-hints). The note of TwoNames (src/workspace.rs) still says that each side misses the code index of the other; only the memory part applies. index --verify and migrate-memories gave it before; codescout index gives it since that branch. Closes when: the note for a submodule names the memory points only.
